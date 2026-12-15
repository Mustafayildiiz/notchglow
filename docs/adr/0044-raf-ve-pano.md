# 0044 — Dosya rafı ve pano geçmişi (`R-01..R-04`, SRS `8.1 #15`)

- Tarih: 2026-12-14
- Durum: Kabul

## Bağlam

Faz 4 Dilim 1 kapsamında kullanıcıların sık kullandığı dosya/klasörleri kopyalamadan notch rafına bırakabilmesi (`R-01`), kopyalanan metin/bağlantı/görsellerin polling olmadan izlenip geri kopyalanabilmesi (`R-02`), parola yöneticilerinin işaretlediği gizli içeriklerin atlanması (`R-03`) ve silinen/taşınan kaynak dosyaların eksik olarak işaretlenip temizlenebilmesi (`R-04`) gerekiyor.

## Karar

- **Sıfır yoklama (`NF-04`):** Pano değişikliği `ng_platform::event_loop::EventLoop` penceresinde `AddClipboardFormatListener` / `WM_CLIPBOARDUPDATE` ile izlenir (`Signal::ClipboardUpdate`). Dosya bırakma notch ve gizli göz atma şeridi (`PeekStrip`) üzerinde OLE `IDropTarget` (`RegisterDragDrop`, yedeği `WM_DROPFILES`) ile çalışır (`WindowMsg::{DragEnter, DragLeave, DropFiles}`): dosya üzerine gelir gelmez notch görünür, Raf › Dosyalar sekmesine açılır ve bırakılınca `Event::ShelfDrop` yayar. Eksik dosyalar raf açılışında (`ShelfCommand::RefreshMissing`) yoklanır.
- **Yalnızca yol ve önbellek sınırları (`R-01`, `8.1 #15`):**
  - Dosya rafı dosya baytlarını kopyalamaz; yalnızca yolları `%APPDATA%\NotchGlow\shelf.toml` altında atomik (`.tmp` → `rename`) tutar.
  - Pano geçmişi `10..=200` (varsayılan `50`) öğe tutar. Görseller `"PNG"`, `CF_DIBV5` veya `CF_DIB` biçimlerinden WIC (`IWICImagingFactory`) ile PNG'ye çevrilir, en çok `4 MB`/öğe ve toplam `100 MB` sınırıyla `%LOCALAPPDATA%\NotchGlow\cache\clips\<id>.png` altında saklanır. Eski veya silinen öğelerin PNG dosyaları ile açılıştaki yetim PNG'ler diskten kaldırılır.
  - Panoya geri yazarken (`write_text` / `write_image_png`) hem `"PNG"` hem klasik `CF_DIB` yazılır ve `GetClipboardSequenceNumber()` değeri `SELF_SEQ` atomiğinde tutularak kendi `WM_CLIPBOARDUPDATE` yankısı atlanır.
- **Parola yöneticisi süzgeci (`R-03`):** `[shelf] skip_passwords = true` varsayılan olarak açıktır; `ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, `Password`, `org.nspasteboard.ConcealedType` ve `CanIncludeInClipboardHistory == 0` biçimleri varsa pano okunmaz. Pano içerikleri loglara yazılmaz (`NF-11`).
- **Arayüz (`ng-notch` & `ng-settings`):** 4. sekme (`TAB_SHELF = 3`, `Icon::Raf`) içinde `Dosyalar` ve `Pano` alt sekmeleri, boş bırakma alanı, 4 sütunlu dosya ızgarası, toplu seçim silme başlığı, `20×20` önizlemeli pano listesi (Figma `246:2397/2623/2835/3023`) ve `Ayarlar › Raf ve Pano` sayfası (Figma `250:134384`) bulunur.
- **Hızlı Sürükle-Bırak Tepsisi (`X-02`):**
  - `DropTarget::DragOver` imleç konumunu `ScreenToClient` ile `WindowMsg::DragOver { x, y }` olarak iletir. Dosya sürüklenirken `Raf › Dosyalar` alt çubuğunda 4 bırakma hedefi açılır: **Raf** (varsayılan), **Aç**, **Taşı** ve **Paylaş**.
  - İmleç hangi hapın üzerine gelirse o hedef vurgulanır (`ShelfDropAction`); fare bırakıldığında seçilen eylem `Event::ShelfQuickAction` ile tek adımda uygulanır (**Aç**: en fazla 5 dosyayı varsayılan uygulamayla açar; **Paylaş**: `CF_HDROP` olarak panoya kopyalar ve `SELF_SEQ` ile kendi yankısını süzer; **Taşı**: arka plan `ng-shelf-move` iş parçacığında Windows `IFileOpenDialog` + `FOS_PICKFOLDERS` klasör seçici açıp çakışmalarda `(2)` eki üreterek ve farklı sürücüler arasında kopyala+sil yedeğiyle taşır).
  - Dosya **Raf** hedefine bırakıldıktan sonra alt çubukta kompakt hızlı eylem çubuğu (**Aç · Taşı · Paylaş · ×**) belirir. Taşınan dosya raftaysa `Event::ShelfMoved` ile `shelf.toml` yolu anında güncellenir.
