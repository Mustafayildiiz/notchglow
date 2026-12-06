# ADR 0028: Notch'ta klavyeyle gezinme

- **Tarih:** 2026-12-06
- **Durum:** Kabul edildi
- **İlgili:** V-08, NF-07, ADR 0015, ADR 0026; Figma "11 Erişilebilirlik" `128:1898` (odak halkası), `128:2248` (sıra)

## Bağlam

Ayarlar penceresi ve tepsi menüsü zaten klavyeyle tam gezilir. Notch ise etkinleşmeyen bir
penceredir (`WS_EX_NOACTIVATE`, `MA_NOACTIVATE`): fare ona odak vermez, böylece çalan oyunun,
editörün klavyesi bozulmaz. Bu yüzden notch'a klavye ancak kullanıcı isterse verilebilir.

## Karar

- **Giriş:** Panel global kısayolla (Win+Alt+N) açılınca notch penceresi öne alınır
  (`PopupWindow::activate`) ve önceki pencere saklanır. Fareyle ya da otomatik açılan panel
  klavye almaz; oyun ve yazı akışı bozulmaz.
- **Tuşlar:** Tab / Shift+Tab ve ok tuşları öğeler arasında dolaşır (kıyıda sarar); odaktaki öğe ilerleme, ses ya da söz satırlarıysa oklar onu ayarlar (sağ/yukarı artırır, sol/aşağı azaltır: 5 sn sarma, 5 puan ses, söz kaydırma), Tab yine öğe değiştirir. Home / End
  ilk ve son öğeye gider, Enter / Boşluk etkinleştirir (fare tıklamasıyla aynı `activate_hit`
  yolu), Esc paneli kapatır ve odağı önceki pencereye geri verir. Başka pencere öne geçerse
  (Alt+Tab, tıklama) gezinme biter, odak geri verilmez.
- **Sıra:** sekmeler (Medya, varsa Pomodoro), sonra panelin içeriği: medyada önceki, oynat /
  duraklat, sonraki (yalnızca etkin olanlar), sözler, oynatıcı seçici (açıksa satırları), ses (ilerleme çubuğu kontrollerden önce, sarılabiliyorsa);
  söz görünümünde başa "Pencereye al"; Pomodoro'da etkin düğmeler. Figma `128:2248` kontrol
  merkezi için çizilmiş; sıra ilkesi (Tab öğeler arası, ok modül içi, Esc kapatır) aynen alındı.
- **Süzülen söz penceresi:** Açıkken kısayol klavyeyi ona verir (ikinci basış geri alır). Sıra: Geri, Kapat, söz satırları (oklar kaydırır, Enter ortadaki satıra sarar), Senkronize et / Tekrar dene, ilerleme, önceki, oynat, sonraki, ses. Esc pencereyi kapatmaz, odağı önceki pencereye verir.
- **Halka:** `color/focus-ring`, 2 px çizgi, öğeden 2 px dışta (Figma `128:1898`). İlk tuşa
  basınca belirir; fareyle tıklayınca kaybolur (klavye yine çalışır). Yalnızca açık panelde.
- **Platform:** `PopupWindow::enable_keys` notch penceresinde tuş ve etkinlik kaybı iletmeyi
  açar; fareyle etkinleşme yine kapalı. Shift+Tab geri gider. `shell::restore_foreground`
  odağı geri verir. Sistem öne almaya izin vermezse panel açık kalır, klavye gelmez
  (`kbd_activate_refused` günlüğe yazılır).

## Ertelenenler

- Ekran okuyucu (UIA) açık notch'u öğe öğe bildirmiyor: notch DirectComposition yüzeyi, UIA
  sağlayıcısı ayrı iş (Faz 5).
- Çoklu monitörde odak en çok kesişen monitörün notch'unda (NF-07 çoklu monitör ayrı iş).
