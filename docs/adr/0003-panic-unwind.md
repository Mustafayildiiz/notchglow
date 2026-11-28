# ADR 0003: `panic = "unwind"` zorunlu, WndProc panik yalıtımı

- **Tarih:** 2026-11-28
- **Durum:** Kabul edildi
- **İlgili:** NF-06

## Bağlam
NF-06: bir modüldeki hata diğer modülleri durdurmamalı. `ModuleHost` bunu `catch_unwind` ile sağlar. Ancak:
1. `panic = "abort"` profilinde `catch_unwind` hiç çalışmaz; ilk panik süreci sonlandırır. Bu profil boyut için sık önerilir.
2. Pencere yordamları `extern "system"` fonksiyonlardır. Rust 1.81'den beri bu sınırdan dışarı taşmaya çalışan bir panik süreci sonlandırır.

## Karar
- Workspace `Cargo.toml` içinde `[profile.dev]` ve `[profile.release]` için `panic = "unwind"` açıkça yazılır. `abort`'a geçmek bu ADR'nin değiştirilmesini gerektirir.
- Her WndProc gövdesi `ng_platform::guard::guarded` içinde çalışır. Panik yakalanır, log'a yalnızca sabit bir hata türü yazılır (`panic_in_wndproc`) ve mesaj `DefWindowProcW`'ya bırakılır.
- Panik kancası panik mesajını log'a yazmaz, çünkü mesaj kullanıcı verisi içerebilir.

## Doğrulama
- `ng-core` testi `panicking_module_is_isolated`: panik atan modül devre dışı kalır, diğeri çalışmaya devam eder.
- `ng-platform` testi `panic_in_wndproc_does_not_abort`: panik atan pencere yordamından sonra süreç ve pencere çalışmaya devam eder.
