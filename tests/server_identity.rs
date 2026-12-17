//! Validação dos tokens JWT: os do login e os de um emissor externo opcional.

use eh80_camera::server::config::AuthConfig;
use eh80_camera::server::identity::TokenVerifier;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};

const SECRET: &str = "segredo-de-teste-com-mais-de-32-caracteres";
// Chaves ES256 descartáveis, só para estes testes (ver tests/fixtures/README.md).
const ES_PRIVATE_A: &str = include_str!("fixtures/test-only-es256-a-private.pem");
const ES_PUBLIC_A: &str = include_str!("fixtures/test-only-es256-a-public.pem");
const ES_PRIVATE_B: &str = include_str!("fixtures/test-only-es256-b-private.pem");

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn hs256(issuer: Option<&str>, audience: Option<&str>) -> TokenVerifier {
    TokenVerifier::new(&AuthConfig {
        algorithm: Algorithm::HS256,
        key: SECRET.into(),
        issuer: issuer.map(Into::into),
        audience: audience.map(Into::into),
        previous_key: None,
        not_before: None,
    })
    .unwrap()
}

fn es256() -> TokenVerifier {
    TokenVerifier::new(&AuthConfig {
        algorithm: Algorithm::ES256,
        key: ES_PUBLIC_A.into(),
        issuer: None,
        audience: None,
        previous_key: None,
        not_before: None,
    })
    .unwrap()
}

fn sign_hs(claims: Value) -> String {
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(SECRET.as_bytes()).unwrap(),
    )
    .unwrap()
}

fn sign_es(private_pem: &str, claims: Value) -> String {
    encode(
        &Header::new(Algorithm::ES256),
        &claims,
        &EncodingKey::from_ec_pem(private_pem.as_bytes()).unwrap(),
    )
    .unwrap()
}

#[test]
fn hs256_valido_devolve_o_sub() {
    let token = sign_hs(json!({ "sub": "rafa", "exp": now() + 60 }));
    assert_eq!(hs256(None, None).verify(&token).as_deref(), Some("rafa"));
}

#[test]
fn es256_com_chave_publica_valida_o_token() {
    let token = sign_es(ES_PRIVATE_A, json!({ "sub": "u-42", "exp": now() + 60 }));
    assert_eq!(es256().verify(&token).as_deref(), Some("u-42"));
}

#[test]
fn es256_assinado_por_outra_chave_e_recusado() {
    let token = sign_es(ES_PRIVATE_B, json!({ "sub": "u-42", "exp": now() + 60 }));
    assert_eq!(es256().verify(&token), None);
}

#[test]
fn algoritmo_diferente_do_configurado_e_recusado() {
    // Um verificador ES256 não aceita HS256, mesmo com a chave pública como segredo.
    let token = sign_hs(json!({ "sub": "rafa", "exp": now() + 60 }));
    assert_eq!(es256().verify(&token), None);
    // E o inverso: um verificador HS256 não aceita ES256.
    let token = sign_es(ES_PRIVATE_A, json!({ "sub": "rafa", "exp": now() + 60 }));
    assert_eq!(hs256(None, None).verify(&token), None);
}

#[test]
fn token_sem_exp_ou_sem_sub_e_recusado() {
    let v = hs256(None, None);
    assert_eq!(v.verify(&sign_hs(json!({ "sub": "rafa" }))), None);
    assert_eq!(v.verify(&sign_hs(json!({ "exp": now() + 60 }))), None);
}

#[test]
fn token_expirado_e_recusado() {
    let token = sign_hs(json!({ "sub": "rafa", "exp": now() - 3600 }));
    assert_eq!(hs256(None, None).verify(&token), None);
}

#[test]
fn sub_invalido_e_recusado() {
    let v = hs256(None, None);
    for sub in ["".to_owned(), "a\nb".to_owned(), "x".repeat(257)] {
        let token = sign_hs(json!({ "sub": sub, "exp": now() + 60 }));
        assert_eq!(v.verify(&token), None, "sub {sub:?}");
    }
}

#[test]
fn emissor_configurado_e_obrigatorio() {
    let v = hs256(Some("app-original"), None);
    let certo = sign_hs(json!({ "sub": "rafa", "exp": now() + 60, "iss": "app-original" }));
    let errado = sign_hs(json!({ "sub": "rafa", "exp": now() + 60, "iss": "outro" }));
    let ausente = sign_hs(json!({ "sub": "rafa", "exp": now() + 60 }));
    assert_eq!(v.verify(&certo).as_deref(), Some("rafa"));
    assert_eq!(v.verify(&errado), None);
    assert_eq!(v.verify(&ausente), None);
}

#[test]
fn audiencia_configurada_e_obrigatoria() {
    let v = hs256(None, Some("eh80-camera"));
    let certo = sign_hs(json!({ "sub": "rafa", "exp": now() + 60, "aud": "eh80-camera" }));
    let errado = sign_hs(json!({ "sub": "rafa", "exp": now() + 60, "aud": "outro-servico" }));
    let ausente = sign_hs(json!({ "sub": "rafa", "exp": now() + 60 }));
    assert_eq!(v.verify(&certo).as_deref(), Some("rafa"));
    assert_eq!(v.verify(&errado), None);
    assert_eq!(v.verify(&ausente), None);
}

#[test]
fn sem_audiencia_configurada_o_aud_do_token_e_ignorado() {
    let token = sign_hs(json!({ "sub": "rafa", "exp": now() + 60, "aud": "qualquer" }));
    assert_eq!(hs256(None, None).verify(&token).as_deref(), Some("rafa"));
}

#[test]
fn chave_pem_invalida_e_erro_de_configuracao() {
    let config = AuthConfig {
        algorithm: Algorithm::ES256,
        key: "isto não é um PEM".into(),
        issuer: None,
        audience: None,
        previous_key: None,
        not_before: None,
    };
    assert!(TokenVerifier::new(&config).is_err());
}

// ---- Rotação de chave e corte global ----

const ES_PUBLIC_B: &str = include_str!("fixtures/test-only-es256-b-public.pem");

/// Chave atual B e, durante a rotação, a anterior A.
fn es256_em_rotacao() -> TokenVerifier {
    TokenVerifier::new(&AuthConfig {
        algorithm: Algorithm::ES256,
        key: ES_PUBLIC_B.into(),
        issuer: None,
        audience: None,
        previous_key: Some(ES_PUBLIC_A.into()),
        not_before: None,
    })
    .unwrap()
}

#[test]
fn na_rotacao_aceita_a_chave_atual_e_a_anterior() {
    let v = es256_em_rotacao();
    let nova = sign_es(ES_PRIVATE_B, json!({ "sub": "u-1", "exp": now() + 60 }));
    let antiga = sign_es(ES_PRIVATE_A, json!({ "sub": "u-2", "exp": now() + 60 }));
    assert_eq!(v.verify(&nova).as_deref(), Some("u-1"));
    assert_eq!(v.verify(&antiga).as_deref(), Some("u-2"));
}

#[test]
fn sem_a_chave_anterior_os_tokens_antigos_caem() {
    let v = TokenVerifier::new(&AuthConfig {
        algorithm: Algorithm::ES256,
        key: ES_PUBLIC_B.into(),
        issuer: None,
        audience: None,
        previous_key: None,
        not_before: None,
    })
    .unwrap();
    let antiga = sign_es(ES_PRIVATE_A, json!({ "sub": "u-2", "exp": now() + 60 }));
    assert_eq!(v.verify(&antiga), None);
}

#[test]
fn chave_anterior_invalida_e_erro_de_configuracao() {
    let config = AuthConfig {
        algorithm: Algorithm::ES256,
        key: ES_PUBLIC_B.into(),
        issuer: None,
        audience: None,
        previous_key: Some("isto não é um PEM".into()),
        not_before: None,
    };
    assert!(TokenVerifier::new(&config).is_err());
}

#[test]
fn corte_global_recusa_tokens_anteriores_e_sem_iat() {
    let corte = now() - 100;
    let v = TokenVerifier::new(&AuthConfig {
        algorithm: Algorithm::HS256,
        key: SECRET.into(),
        issuer: None,
        audience: None,
        previous_key: None,
        not_before: Some(corte),
    })
    .unwrap();
    let depois = sign_hs(json!({ "sub": "rafa", "iat": corte, "exp": now() + 60 }));
    let antes = sign_hs(json!({ "sub": "rafa", "iat": corte - 1, "exp": now() + 60 }));
    let sem_iat = sign_hs(json!({ "sub": "rafa", "exp": now() + 60 }));
    assert_eq!(v.verify(&depois).as_deref(), Some("rafa"));
    assert_eq!(v.verify(&antes), None);
    assert_eq!(v.verify(&sem_iat), None);
}

#[test]
fn token_de_uso_desconhecido_e_recusado() {
    let v = hs256(None, None);
    let acesso = sign_hs(json!({ "sub": "rafa", "exp": now() + 60, "token_use": "access" }));
    let outro = sign_hs(json!({ "sub": "rafa", "exp": now() + 60, "token_use": "id" }));
    let renovacao = sign_hs(json!({ "sub": "rafa", "exp": now() + 60, "token_use": "refresh" }));
    assert_eq!(v.verify(&acesso).as_deref(), Some("rafa"));
    assert_eq!(v.verify(&outro), None);
    assert_eq!(v.verify_refresh(&outro), None);
    assert_eq!(v.verify(&renovacao), None);
    assert_eq!(v.verify_refresh(&renovacao).as_deref(), Some("rafa"));
}
