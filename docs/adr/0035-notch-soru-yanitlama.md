# ADR 0035: Claude'un sorusunu notch'tan yanıtlama

- **Tarih:** 2026-12-10
- **Durum:** Kabul edildi (kullanıcı onayı, Figma taslakları "Agent — soru (tek / çoklu seçim)")
- **İlgili:** A-01, A-02, NF-09; ADR 0031, 0033, 0034

## Bağlam

Claude Code'un `AskUserQuestion` aracı en çok dört çoktan seçmeli soru sorar. Belgelenen yol: eşzamanlı bir
`PreToolUse` hook'u `permissionDecision: "allow"` ile birlikte `updatedInput` içinde özgün soruları ve
`answers` eşlemesini (soru metni → seçenek adı; çoklu seçimde virgülle) döndürürse araç sormadan çalışır.

## Karar

- **Ayrı argüman:** soru hook'u `--agent-ask` ile çalışır. Eşzamansız durum hook'u (`--agent-hook`) aynı
  girdiyi görür ama soru açmaz; yoksa çıktısı yok sayılan ikinci bir soru belirirdi.
- **Aynı kanal:** soru, izin isteğiyle aynı soru-yanıt kanalından gider (ADR 0034, sunucu doğrulaması dahil).
  Uygulama yalnız seçilen sıra numaralarını döndürür; yanıt metnini hook istemcisi özgün girdiden kurar.
- **Yalnız bu araç:** istemci `tool_name` `AskUserQuestion` değilse hiçbir çıktı üretmez; yanlış eşleyiciyle
  kurulsa bile başka araca izin veremez.
- **Sığmayan terminale:** soru 220, seçenek adı 52 birimi aşarsa, seçenekte `preview` ya da görünmeyen /
  yön çeviren karakter varsa notch karışmaz. Açıklama 90 birimde "…" ile kısaltılır.
- **Tıklama güvenliği:** her yeni soru (aynı istekteki ikinci soru dahil) ekrana geldikten sonraki 600 ms
  tıklama sayılmaz; komut soru sırasını taşır, eski soruya ait tıklama işlenmez.
- **Süre:** tüm sorular için toplam 90 sn; dolunca hook çıktısız biter ve Claude Code kendisi sorar.
  "Terminalde yanıtla" bunu hemen yapar.
- **Görünürlük:** yanıt bekleyen soru ya da izin isteği varken, notch bir pencerenin altında kalsa da (akıllı
  ve göz atma modları) gösterilir. Tam ekranda ya da kullanıcı gizlediyse gösterilmez, soru hemen terminale
  bırakılır.
- **Sabit yükseklik:** panel, kümedeki en uzun soruya göre açılır; sorular arasında kısalmaz.
- **Log:** `ask_answered`; soru ve yanıt metni yazılmaz.

## Kurulum

`PreToolUse`, `matcher` `AskUserQuestion`, komut `notchglow.exe --agent-ask`, **eşzamanlı**, `timeout` 100.
Ayar dosyasına kullanıcı kendisi ekler.

## Bilinen sınırlar

- Hook beklerken terminalde soru görünmez: bilgisayar başında yanıtı terminalden vermek isteyen
  "Terminalde yanıtla"ya basar ya da süreyi bekler.
- "Diğer" (serbest metin) notch'tan verilemez; terminale bırakılır.
