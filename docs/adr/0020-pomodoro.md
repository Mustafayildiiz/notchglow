# ADR 0020: Pomodoro durumu, süre ve bitiş bildirimi

- **Tarih:** 2026-12-05
- **Durum:** Kabul edildi
- **İlgili:** P-01..P-04, N-04, N-09, NF-04, NF-06, ADR 0008, ADR 0019

## Bağlam
Pomodoro, notch görünmese de evre bitişini bilmeli, uygulama yeniden açılınca süren seansı sormalı ve boşta işlemci kullanmamalıdır.

## Karar
- **Ayrı modül (`ng-mod-pomodoro`).** Durum ve süre ayarındaki girişler modüldedir; notch yalnızca `Detail::Pomodoro` görünümünü çizer ve `Command::Pomodoro` gönderir.
- **Modül her zaman sunar.** Seans yokken süre ayarı görünümü sunulur; öncelik seçici bunu atlar (`ViewState::idle`), yalnızca zamanlayıcı sekmesinde görünür. Açık panelde sekme seçimi notch'tadır ve panel kapanınca unutulur; etkileşim önceliği de panelle biter.
- **Süre akışı olayla taşınmaz.** Görünüm süreyi `Progress` olarak verir; notch görünürken ve süre akarken gösterilen saniyenin değişeceği ana tek atımlık zamanlayıcı kurar.
- **Evre bitişi duvar saati alarmıdır.** Mutlak süreli beklenebilir zamanlayıcı (`SetWaitableTimer`) uykuda geçen süreyi sayar; iş parçacığı o ana kadar uyur. Bilgisayar uyurken dolan evre uyanınca kapanır, sıradaki evre o andan başlar.
- **Kayıt ayrı dosyadadır** (`%LOCALAPPDATA%\NotchGlow\pomodoro.toml`; `state.toml`'u notch bütün olarak yazar) ve yalnızca geçişlerde, geçici dosya + yeniden adlandırma ile yazılır. Süre akarken bitiş anı, duraklatınca ve düzgün kapanışta kalan süre bulunur. `WM_ENDSESSION` gelince modüller hemen kapatılır.
- **Ses dosyası dağıtılmaz:** `PlaySoundW` ile ses şemasının `SystemNotification` sesi, sistem sesleri oturumunda.

## Sonuçlar
- Sistem saati ileri alınırsa süren evre erken biter; geri alınırsa kalan süre evre süresini aşmaz.
- Kayıt yazılamazsa seans bu çalışmada sürer; yeniden açılışta son başarılı kayıt sorulur, hiç yazılamadıysa sorulmaz (log'a sabit türle yazılır).
- Süren bir Pomodoro varken kapalı notch saniyede bir yeniden çizilir; ölçüm `docs/olcumler.md`'dedir.
