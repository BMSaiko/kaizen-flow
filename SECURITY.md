# Security Policy

## Supported versions

Only the latest release of `kaizen-flow` receives security fixes.

## Reporting a vulnerability

Do not open a public issue. Report privately through GitHub Security Advisories:
<https://github.com/BMSaiko/kaizen-flow/security/advisories/new>

Include the affected version, steps to reproduce and the impact. You will get an acknowledgement as soon as the maintainer can, and a fix or a decision before any public disclosure.

## Scope

kaizen-flow is a single Rust binary (`kf`) and has no telemetry. Relevant reports include path traversal or unsafe file writes in `kf init`, command injection in the commands that run other programs, and leaks of secrets or conversation content in usage reports.

## Supply chain

- CodeQL corre em cada PR, em push para `main` e semanalmente (`.github/workflows/codeql.yml`); os alertas ficam em Security > Code scanning.
- As actions dos workflows estão fixadas por SHA de commit, com a versão em comentário; o Dependabot (`cargo` e `github-actions`) propõe as atualizações.
- Cada workflow declara `permissions` mínimas (`contents: read`; só o necessário em CodeQL e release).
