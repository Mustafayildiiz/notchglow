# 0043 — Codex CLI agent bağlayıcısı (`A-04`)

- Tarih: 2026-12-14
- Durum: Kabul

## Bağlam

Agent modülü (ADR 0030–0037, 0039) Claude Code ve Antigravity'yi destekliyordu; `A-04` kapsamındaki OpenAI Codex CLI bağlayıcısı eksikti. Codex CLI hem yapılandırılmış `hooks.json` standart girdi olaylarını (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PermissionRequest`, `Stop`, `Interrupt`, `SessionEnd`) hem de eski `config.toml` `notify` JSON argümanını (`type: "agent-turn-complete"`, `thread-id`) gönderebilir.

## Karar

- **Codex eşlemesi (`ng-mod-agent::codex`, `SOURCE = "codex"`):**
  - `hooks.json` sözleşmesi: `SessionStart`, `UserPromptSubmit`, `PostToolUse`, `PreModelRequest`, `PostModelRequest` → `running`; `PreToolUse` → `running` + güvenli araç etkinliği (`shell`/`shell_command`/`exec_command`/`Bash`/`PowerShell` → `Command`, `apply_patch`/`write_file`/`edit_file` → `Edit`, `read_file`/`view_file` → `Read`, `grep`/`glob`/`search` → `Search`, `web_search` → `Web`, `WebFetch` → yalnızca sunucu adı); `PermissionRequest` → `waiting`; `Stop`, `Interrupt`, `SessionEnd` → `done`.
  - Eski `config.toml` `notify` sözleşmesi (`--codex-notify`): `thread-id` / `session_id` / `turn-id` ile oturumu tanımlar; `agent-turn-complete` → `done`, `approval-requested` / `AppResponseNeeded` → `waiting`. Hem komut satırı JSON argümanını (`--codex-notify <json>`) hem standart girdiyi destekler.
  - `Stop` yanıt teklifi (`from_stop_reply` + `reply_hook_output`): `stop_hook_active` false iken notch yanıt kutusuna izin verir; yanıt gelirse `{"decision":"block","reason":...}` döndürür.
- **Kaynak ayrımı (`HookSource`):** `--agent-hook` / `--agent-reply` isteğe bağlı `--source <codex|claude|antigravity>` bayrağı alır. Belirtilmezse `HookSource::Auto` çalışır ve `codex::is_hook` (`thread-id`, `turn_id`, `SessionStart`/`Interrupt`/`SessionEnd`, `agent-turn-complete`) Codex girdilerini Claude Code ile çakışmadan ayırır. `claude-code`, `antigravity` ve `codex` oturumları aynı `Tracker` içinde `(source, session)` çiftiyle birlikte yaşar.
- **Gizlilik (NF-09):** `prompt`, `last_assistant_message`, `tool_response`, `transcript_path` ve `input-messages` alanları asla okunmaz, kanala veya günlüğe yazılmaz.

## Bilinen sınırlar

- Codex CLI yerel özel kancaları güven onayı gerektirebilir; kullanıcı kancayı ekledikten sonra Codex TUI `/hooks` içinden etkinleştirir.
