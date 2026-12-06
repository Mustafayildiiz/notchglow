# ADR 0024: Kısayollar sekmesi

- **Tarih:** 2026-12-06
- **Durum:** Kabul edildi
- **İlgili:** S-08, N-04, F-06, E-11, ADR 0019, ADR 0022

## Bağlam
İki global kısayol var (notch: Win+Alt+N, odak: Win+Alt+O). Ayarlarda düzenlenmeleri, çakışmanın gösterilmesi ve varsayılana dönülmesi gerekir.

## Karar
- **Yakalama:** düğmeye basınca pencere tuş bekler. `AppWindow::set_key_capture(true)` iken `WM_KEYDOWN`/`WM_SYSKEYDOWN` birleşimi `AppMsg::Chord` olur; yalnızca kullanıcı isteyince, tek birleşim ve hiçbir yere yazılmaz (E-11). Esc vazgeçer, Delete kısayolu kapatır. Değiştiricisiz ya da desteklenmeyen tuş uyarı verir.
- **Yakalarken kısayollar bırakılır:** kayıtlı kısayol tuşu pencereye ulaşmadan yutar (notch açılıyordu). Pencere `Request::KeyCapture` ile bildirir, uygulama `Event::HotkeyCapture` ile notch'a iletir (`Notch::hold_hotkeys`); yakalama bitince ya da pencere kapanınca şimdiki ayarla yeniden kaydedilir.
- **Çakışma, iki türlü:** (1) Aynı birleşim iki işleve verilemez: pencere uyarı gösterir, `SettingChange::apply` de aynı kontrolü yapar (büyük/küçük harf, sıra, `Control`/`Ctrl` farkı sayılmaz; kapalı kısayol çakışmaz). (2) Başka uygulama tutuyorsa `RegisterHotKey` hata verir: `ng_core::hotkey::set_blocked` ile durum yazılır, satır "Başka bir uygulama kullanıyor" der. Durum, kayıt yenilendikten sonra pencereye itilir.
- **Ayar:** notch kısayolu kapatmak `triggers.hotkey = false` yapar (metin korunur); odak kısayolu boş metindir. `ResetHotkeys` ikisini varsayılana döndürür.

## Sonuçlar
- Windows'un kendi Win+tuş birleşimleri (ör. Win+E) kabuğa gidebilir ve pencereye ulaşmayabilir; bu durumda başka bir birleşim seçilir.
- Notch sayfasındaki "Kısayolla aç" anahtarı kalır; düzenleme yalnızca Kısayollar sekmesindedir.
