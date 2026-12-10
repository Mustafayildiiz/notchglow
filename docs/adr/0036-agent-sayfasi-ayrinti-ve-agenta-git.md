# ADR 0036: Agent sayfası, oturum ayrıntısı ve "Agent'a git"

- **Tarih:** 2026-12-10
- **Durum:** Kabul edildi (kullanıcı onayı, Figma `354:42188`)
- **İlgili:** A-02, A-03, NF-04, NF-09; ADR 0030, 0032, 0034, 0035

## Bağlam

Düz satır listesi tıklanabilir görünmüyordu, "Pipe bağlı" rozeti gereksizdi ve bir oturumun ne yaptığı
görülemiyordu. Panel yalnızca Claude Code'a göre adlandırılmamalı: Codex, Antigravity gibi agent'lar da
aynı protokolle bağlanabilmeli.

## Karar

- **Kartlar:** her oturum çerçeveli bir karttır (proje, durum, agent adı, yaş, ok). Üstüne gelince 140 ms'de
  büyüyüp tek satır bilgi verir (soru, süren işin hedefi ya da ayrıntı). Büyüme payı panel yüksekliğine
  baştan eklenir: panel hover'da boy değiştirmez. Hareketi azalt açıksa animasyonsuz.
- **Sayfalar:** ayrıntı, soru ve izin sayfaları aynı başlığı kullanır (geri, proje, agent, durum). Bekleyen
  soru sayfayı kendiliğinden kaplar; "geri" listeye döner, soran karta tıklamak soruya götürür.
- **Etkinlik:** mesaja isteğe bağlı `activity` (`verb`: command, edit, read, search, web, task, other;
  `target`: en çok 80 karakter) ve `pids` eklendi; sürüm 1 kalır. Claude Code istemcisi `PreToolUse` girdisinden
  yalnız komutun ilk satırını (baştaki `cd … &&` atılır), dosya adını, arama kalıbını ya da sunucu adını alır. Oturum başına son 5 iş
  yalnızca bellekte tutulur; log'a ve diske yazılmaz. İstek (prompt) metni alınmaz.
- **Agent'a git:** istemci üst süreçlerini (kabuğa kadar, en çok 12) gönderir; uygulama en yakın üst sürecin
  görünen penceresini öne getirir, başlığında proje adı geçeni yeğler. Pencere yoksa düğme gösterilmez.
- **"Agent'ta yanıtla":** soruyu bırakır ve pencereyi öne getirir. Tam ekran ya da gizli notch yüzünden
  kendiliğinden bırakılan soru pencere getirmez (odak çalınmaz).
- **Biten oturum:** "Bitti" ve hata veren oturum 2 saat kalır (önceden 1 ve 5 dk; kullanıcı isteği
  2026-12-10, taslak `355:42612`). Kullanıcı büyüyen kartta ya da ayrıntıda "Kaldır" ile atar; süren
  oturum kaldırılamaz, bir sonraki haberde yeniden belirirdi. Hata yalnız ilk 5 dk kapalı notch'u tutar
  ve süren işin önünde sıralanır; biten eskisi gibi 3 sn sonra söner.
- **Açık pencere:** "Agent'a git" yalnız pencere açıkken görünür. Pencereler her sunumda ve agent sayfası
  açılırken yeniden aranır. Süreç numaraları yeniden kullanıldığı için her numara doğum anıyla birlikte
  tutulur; eşleşmeyen süreç yok sayılır.
- **Bağlı değil:** oturum yokken de agent sekmesi açılır ve "Agent bağlı değil" yazar.

## Bilinen sınırlar

- Komut satırına yazılmış bir gizli anahtar, panel açıkken ekranda görünebilir.
- Aynı uygulamada birden çok oturum varsa (Claude masaüstü, VS Code) yalnız pencere öne gelir, içindeki
  oturum seçilmez.
- Konsol, süreç zincirinde olmayan bir pencerede barınıyorsa (varsayılan terminale devredilen kabuk)
  pencere bulunamayabilir.
- Şimdilik yalnız Claude Code için bağlayıcı var; diğer agent'lar protokolü kendileri konuşmalı.
