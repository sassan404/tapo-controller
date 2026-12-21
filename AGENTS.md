# Rules for coding sessions

Read `docs/HANDOFF.md` first: where the work stands, what is next, and what must not change.

## Committing
- Stage files by name. Never use `git add -A`, `git add .` or `git commit -a`.
- Before every commit, show `git status --short` and `git diff --cached --stat`, and stop if
  anything unexpected is staged.
- Never commit logs, songs, maps, archives or other test media. Keep them in
  `local-test-files/`, which is ignored. The pre-commit hook in `.githooks/` refuses them; never
  bypass it with `--no-verify` unless the user asks for it.
- Never push unless the user asks for it.

## Running
- Rust runs on the host:
  `flatpak-spawn --host --directory="$PWD" cargo test --manifest-path src-tauri/Cargo.toml`
- The user starts the app themselves. Don't run `npm run dev` or `tauri dev`.
