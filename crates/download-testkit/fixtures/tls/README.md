Test-only TLS material for the FTPS mock server (`download-testkit::ftp`). No real service
trusts it.

- `ca.der`: "DownloadForge Test CA" (the client trusts this: `TEST_CA_DER`).
- `cert.der` / `key.der`: server certificate CN=localhost, SAN DNS:localhost and IP:127.0.0.1,
  signed by the CA, `CA:FALSE`, serverAuth. P-256, valid 100 years.

Regenerate with openssl: a self-signed CA (`basicConstraints=critical,CA:TRUE`), then a CSR for
localhost signed by it with `CA:FALSE`, `extendedKeyUsage=serverAuth` and the SAN above,
exported as DER (`openssl x509 -outform DER`, key via `openssl pkcs8 -topk8 -nocrypt -outform DER`).
