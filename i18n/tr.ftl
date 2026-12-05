# NotchGlow arayüz metinleri — Türkçe (NF-10)
# Anahtarlar en.ftl ile birebir aynı olmalıdır (ng-core testi denetler).

app-name = NotchGlow
module-failed = { $module } modülü bir hata nedeniyle durduruldu. Diğer özellikler çalışmaya devam ediyor.
already-running = NotchGlow zaten çalışıyor.

# Medya (M-01..M-05; Figma 04, 08)
media-empty-title = Şu an çalan bir şey yok
media-empty-body = Bir oynatıcıda müzik ya da video başlatınca burada görünür.
media-session-active = Etkin
media-playing = çalıyor
media-paused = duraklatıldı
media-unknown-title = Bilinmeyen içerik
media-unknown-player = Oynatıcı
media-volume = %{ $value }
media-volume-none = –
# Şarkı sözleri (M-06; Figma 04 "Medya + şarkı sözleri", "söz bulunamadı", 08 "Söz servisi yanıt vermedi")
lyrics-source = Sözler: LRCLIB
lyrics-loading = Sözler aranıyor…
lyrics-not-found = Bu medya için söz bulunamadı
lyrics-not-found-source = Kaynak: açık söz servisi (LRCLIB)
lyrics-instrumental = Bu şarkı enstrümantal
lyrics-error-title = Söz servisi yanıt vermedi
lyrics-error-body = Müzik çalmaya devam ediyor. { $secs } sn sonra kendiliğinden yeniden denenecek.
lyrics-error-body-manual = Müzik çalmaya devam ediyor.
lyrics-retry = Tekrar dene
lyrics-sync = Senkronize et
lyrics-window-idle-title = Şu an çalan bir şey yok
lyrics-window-idle-body = Müzik başlayınca sözler burada görünür
# Tepsi simgesi menüsü (T-24; Figma 06 "Tepsi simgesi menüsü")
tray-status = Sürüm { $version } · çalışıyor
tray-hide = Notch’u gizle
tray-show = Notch’u göster
tray-exit = Çıkış
tray-appearance = Görünüm
update-check = Güncellemeleri denetle
update-checking = Denetleniyor…
update-current = Güncel
update-available = Yeni sürüm
update-downloading = İndiriliyor…
update-restart = Yeniden başlat ve güncelle
update-failed = Denetlenemedi
update-retry = Yeniden dene
update-ready = NotchGlow { $release } hazır
update-notice-button = Yeniden başlat
theme-liquid-glass = Liquid Glass
theme-material-you = Material You
theme-frosted-glass = Buzlu Cam
theme-flat = Düz
theme-high-contrast = Yüksek Kontrast
tone-dark = Koyu
tone-light = Açık
shape-notch = Notch
shape-island = Yüzen ada
# Pomodoro (P-01..P-04)
pomodoro-new = Yeni seans
pomodoro-focus-length = Odak süresi
pomodoro-break-length = Kısa mola
pomodoro-count = Seans sayısı
pomodoro-minutes = { $value } dk
pomodoro-minutes-empty = — dk
pomodoro-start = Başlat
pomodoro-pause = Duraklat
pomodoro-resume = Devam et
pomodoro-reset = Sıfırla
pomodoro-focus-header = Odak seansı { $n }/{ $total }
pomodoro-break-header = Mola · { $n }/{ $total } bitti
pomodoro-paused-suffix = · duraklatıldı
pomodoro-next-break = Sonraki: mola { $value } dk
pomodoro-next-focus = Sonraki: odak { $value } dk
pomodoro-last = Son seans
pomodoro-pill-focus = Odak
pomodoro-pill-break = Mola
pomodoro-pill-paused = Duraklatıldı
pomodoro-ask-title = Önceki seans devam etsin mi?
pomodoro-ask-body = Uygulama kapanmadan önce “{ $session }” seansında { $time } kalmıştı.
pomodoro-expired-title = Önceki seansın süresi dolmuş
pomodoro-expired-body = “{ $session }” seansı uygulama kapalıyken bitti.
pomodoro-ask-focus = Odak { $n }/{ $total }
pomodoro-ask-break = Mola { $n }/{ $total }
pomodoro-discard = İptal et
pomodoro-to-break = Molaya geç
pomodoro-to-focus = Odağa geç
pomodoro-ok = Tamam
pomodoro-focus-done = Odak bitti
pomodoro-break-started = Mola başladı · { $value } dk
pomodoro-break-done = Mola bitti
pomodoro-focus-started = Odak başladı · { $value } dk
pomodoro-all-done = Seanslar bitti
pomodoro-all-done-body = { $count } odak · toplam { $sum } dk

# Odak modu (F-01..F-06)
focus-name = Odak modu
focus-button-on = Odak açık
focus-menu-on = Açık
focus-toast-on = Odak modu açık
focus-toast-off = Odak modu kapalı
