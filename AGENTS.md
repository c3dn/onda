# AGENTS.md — Onda

Local-first desktop voice dictation studio for Windows and macOS built with Rust, Tauri v2, React, TypeScript, `whisper.cpp`, and `llama.cpp`.

## Key Documentation

- `README.md` — Product overview, speed modes, installation, and local build instructions.
- `PRODUCT.md` — Product specification, operating profiles, and primary UI surfaces (`PillApp`, `OnboardingWizard`, `HubApp`).
- `DESIGN.md` — Visual design system and interaction guidelines.

## Commands

```bash
npm install
npm run build        # TypeScript check + Vite frontend build
npm run tauri:dev    # Run desktop app in development mode
npm run tauri:build  # Build native release installer
```

## CMDB & Documentation Policy

- **CMDB manifest:** Any PR that changes release distribution, application metadata, or external integrations MUST update `.nyxta/cmdb.yaml` in the same PR.
- **Keep docs current:** User-facing changes MUST update `README.md`, `PRODUCT.md`, or `DESIGN.md` in the same PR.
- **Public-repo guardrail:** This repository is **public**. NEVER commit private IP addresses, internal or home-network hostnames, internal-only URLs, personal email addresses, or internal infrastructure/identity-provider details in `AGENTS.md`, `.nyxta/cmdb.yaml`, or documentation. Any private organizational bindings live exclusively in private `c3dn/nyxta-cloud`.
