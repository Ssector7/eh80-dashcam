# Chaves de teste

Os arquivos `test-only-*.pem` são pares de chaves ES256 **descartáveis**, gerados só para os testes de validação de JWT (`tests/server_identity.rs`). Não protegem nada e não devem ser usados fora dos testes. Gere outros com:

```
openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out private.pem
openssl pkey -in private.pem -pubout -out public.pem
```
