# 0039 — Antigravity agent bağlayıcısı ve kart klavye gezinmesi

- Tarih: 2026-12-13
- Durum: Kabul

## Bağlam

Agent modülü (ADR 0030–0037) şimdiye kadar yalnızca Claude Code hook girdilerini (`snake_case` ve `session_id`) tanıyordu. Antigravity'nin yaşam döngüsü hook'ları (`hooks.json`) ise `camelCase` protojson (`hookEventName`, `conversationId`, `workspacePaths`, `toolCall`, `terminationReason`) gönderir ve standart çıktıda katı protojson (`{}` ya da `Stop` için `{"decision":"continue","reason":...}`) bekler. Ayrıca `Ask` yapısında kaynak sabit olarak `"claude-code"` varsayılıyordu.

## Karar

- **Kaynak genelleştirmesi:** `Ask` yapısına `source` alanı eklendi (`serde(default)` ile eski satırlar `"claude-code"` kalır). Modül ve oturum anahtarları her zaman `(source, session)` çiftini kullanır.
- **Antigravity eşlemesi (`ng-mod-agent::antigravity`):**
  - `SessionStart`, `PreInvocation` → `running`.
  - `PostToolUse` (`hooks.json`'daki tercih edilen araç kancası) → `running` + araç etkinliği (`run_command`, `edit_file`/`write_file`, `read_file`/`view_file`, `grep_search`/`find_by_name`/`list_dir`, `search_web`/`read_url_content`, `invoke_subagent`/`run_workflow`, `call_mcp_tool`). `PreToolUse` gelirse `ask_question` → `waiting` ve araç etkinliği de desteklenir.
  - `Stop`: `terminationReason == "ERROR"` veya `error` doluysa → `error`, aksi halde → `done`.
  - Başlık (`title`): `cwd` içindeki son klasör adı; boşsa `workspacePaths[0]`'dan alınır.
- **`PreToolUse` kuralı:** Antigravity `PreToolUse` çıktısında `decision` alanı olmayan `{}` yanıtını aracın reddedilmesi olarak yorumlar; `"decision": "allow"` döndürmek ise kullanıcının güvenlik onaylarını atlayacağı için edilgen `--agent-hook` kancası `PreToolUse` yerine `PostToolUse` üzerinde bağlanır (`SessionStart`, `PreInvocation`, `PostToolUse`, `Stop`).
- **Katı protojson çıktı sözleşmesi:** `--agent-hook` Antigravity girdisi için her zaman `{}` yazar (hiçbir `PreToolUse` kararını ezmez ve Antigravity'nin ayrıştırıcı hatası loglamasını önler). `--agent-reply` (`Stop`) yalnızca kullanıcı notch'tan yanıt gönderirse `{"decision":"continue","reason":...}`, aksi halde `{}` döndürür.
- **Gizlilik (NF-09):** `lastUserInput`, dosya içerikleri, `Replacement`, alt agent `Prompt`'ları ve URL sorgu dizeleri asla okunmaz, kanala veya günlüğe yazılmaz.
- **Kurulum:** NotchGlow kullanıcının `~/.gemini/config/hooks.json` dosyasına yazmaz; yapılandırmayı kullanıcı ekler.
- **Klavye gezinmesi (A-02, V-08):** Agent sayfasındaki tüm etkileşimli öğeler (liste kartları, büyüyen kartın "Agent'a git" / "Kaldır" düğmeleri, "Geri", ayrıntı/izin/soru/yanıt düğmeleri) `Tab`/`Shift+Tab`/oklarla gezilir ve `color/focus-ring` ile vurgulanır. "Yanıtla" klavyeyle seçilince odak yanıt kutusuna devredilir.

## Bilinen sınırlar

- Antigravity `hooks.json` içinde ayrı bir `PermissionRequest` olayı yoktur; araç onayları Antigravity arayüzünde sorulur.
- `Stop` hook'unda son yardımcı yanıt metni gönderilmediği için "Bitince yanıtla" kartında "Agent dedi ki" alanı boş kalır.
