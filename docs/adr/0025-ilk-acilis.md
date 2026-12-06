# ADR 0025: İlk açılış karşılaması ve canlı önizleme

- **Tarih:** 2026-12-06
- **Durum:** Kabul edildi
- **İlgili:** S-07, S-10, S-03, V-01, V-02, N-04, N-10, N-11, S-05, ADR 0019, ADR 0022, ADR 0024

## Bağlam
Figma "10 İlk açılış" 5 adımı çizer (dil, tema ve şekil, görünürlük, izinler, kısayollar). Taskbar, Işıl maskotu, bildirim/konum/takvim/agent bağlantıları ve bazı kısayollar henüz yazılmadı; yazılmamış özellik ilk açılışta gösterilmez.

## Karar
- **Yeni pencere yok:** karşılama ayarlar penceresinin bir kipidir (`Ui.wizard`); aynı D2D çizimi, klavye ve UI Automation. `SettingsWindow::open_wizard` 720×520 ve sistem düğmesiz açar. Pencereyi kapatmak (Alt+F4) atlamaktır.
- **Gösterim:** `[general] first_run_done` yoksa eski kurulumdur ve tamamlanmış sayılır; yeni kurulumda ve bozuk dosyadan sonra `false`. "Bütün ayarları sıfırla" bu işareti korur.
- **Adımlar:** (1) logo, dil; (2) tema kartları, şekil, ton ("sistemi takip et" ve taskbar biçimi yok); (3) görünürlük kartları, açılış ekranı (Akıllı/Son açılan), tetikleyiciler; (4) Başlangıç: Windows ile başlat, güncellemeleri denetle; (5) ayarlardaki gerçek kısayollar. Bitir ve Atla `SettingChange::FirstRunDone` gönderip pencereyi kapatır.
- **Canlı önizleme (S-10):** seçim anında `SettingChange` olarak yazılır (tek yol, ADR 0019). Gerçek notch ve pencerenin kendisi seçilen temayla yeniden kurulur; ayrı bir sahte önizleme çizilmez. Atla, o ana kadar yapılan seçimleri korur, geri almaz.
- **Başlangıç adımında** kapalı öğeler (dev derlemesi, güncelleyicisiz yapı) devre dışı gösterilir.

## Sonuçlar
- Işıl ve taskbar önizlemesi, ilgili modüller gelince S-10'a eklenir.
- Karşılama bir daha açılmaz; yeniden açma yolu şimdilik yok.
