use thiserror::Error;

/// Erros do cliente.
#[derive(Debug, Error)]
pub enum Error {
    /// Falha de rede, HTTP ou de decodificação da resposta.
    #[error("falha de rede ou de resposta: {0}")]
    Http(#[from] reqwest::Error),

    /// Código 504: chave ausente ou inválida. É erro de configuração.
    #[error("chave da API ausente ou inválida (504): {0}")]
    InvalidKey(String),

    /// Código 401: a chave não tem permissão para a operação.
    #[error("sem permissão (401): {0}")]
    Unauthorized(String),

    /// Código 503: limite de requisições da plataforma excedido.
    #[error("limite de requisições excedido (503): {0}")]
    RateLimited(String),

    /// O próprio servidor segurou a chamada para não estourar o limite da
    /// plataforma (por exemplo, 5 por minuto nos alertas). Vale tentar de novo
    /// depois de `retry_after`.
    #[error("limite local de chamadas à plataforma, tente em {retry_after:?}")]
    Throttled { retry_after: std::time::Duration },

    /// Código 505: a plataforma demorou demais para responder.
    #[error("timeout da plataforma (505): {0}")]
    PlatformTimeout(String),

    /// Código 400: parâmetro inválido.
    #[error("parâmetro inválido (400): {0}")]
    BadRequest(String),

    /// Qualquer outro código de erro da plataforma.
    #[error("erro da plataforma ({code}): {msg}")]
    Platform { code: i64, msg: String },

    /// A resposta veio com sucesso, mas sem o campo `data` esperado.
    #[error("a resposta não trouxe dados")]
    EmptyData,

    /// O comando foi recusado para o dispositivo (aparece em `failList`).
    #[error("comando recusado para o dispositivo {device}: {reason}")]
    CommandRejected { device: String, reason: String },

    /// Falha ao consultar a fonte de permissões.
    #[error("falha ao consultar permissões: {0}")]
    Access(String),

    /// Configuração do servidor inválida.
    #[error("configuração inválida: {0}")]
    Config(String),

    /// Variável de ambiente obrigatória não definida.
    #[error("variável de ambiente {0} não definida")]
    MissingEnv(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;
