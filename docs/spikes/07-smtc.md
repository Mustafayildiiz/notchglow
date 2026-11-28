# Spike 07: SMTC — medya oturumları, kapak, olaylar

- **Tarih:** 2026-11-28
- **SRS:** M-01, M-02, M-05 (M-03 kapak, NF-04, NF-01)
- **Kod:** `spikes/07-smtc/`. Kullanım: `spike-07-smtc [--secs N] [--toggle]`.
- **Gizlilik:** şarkı adı, sanatçı ve albüm yazdırılmadı. Yalnızca uygulama kimliği, alanların dolu olup olmadığı, olay sayıları ve kapak boyutu/süresi kaydedildi.

## Ne denendi
- `GlobalSystemMediaTransportControlsSessionManager::RequestAsync` → `GetSessions`, `GetCurrentSession`.
- Yöneticide `SessionsChanged` ve `CurrentSessionChanged` dinlendi.
- Açılıştaki her oturumda `MediaPropertiesChanged`, `PlaybackInfoChanged` ve `TimelinePropertiesChanged` dinlendi.
- **Kapak:** `Thumbnail().OpenReadAsync()` → `CreateStreamOverRandomAccessStream` → WIC decoder → 32bpp PBGRA. Bu, D2D'ye verilecek biçimdir.
- **M-02:** dinleme sonunda geçerli oturumda `TryTogglePlayPauseAsync` iki kez çağrıldı.
- **Kullanıcı 90 s içinde:** duraklat/oynat, sonraki şarkı, Spotify'ı açıp çalma (iki oynatıcı aynı anda).

## Ölçüm

| Ölçü | Değer |
| --- | --- |
| Açılışta oturum | 1 (tarayıcı; başlık ve sanatçı dolu, albüm boş, durum Playing) |
| Kapak | 350×350, WIC çözme **15,7–16,9 ms** |
| SMTC + kapak sonrası bellek | private WS 0,90 → 1,62 MB (+0,7), commit 1,21 → 2,45 MB |
| `SessionsChanged` | 1 (Spotify açıldı) |
| `CurrentSessionChanged` | 1 |
| `PlaybackInfoChanged` | 6 |
| `TimelinePropertiesChanged` | 3 (ortalama 18,7 s aralık; oynatıcı kendisi seyrek bildiriyor) |
| `MediaPropertiesChanged` | **0** (aşağıda not) |
| `TryTogglePlayPauseAsync` ×2 | true / true (müzik 1,5 s durup devam etti) |
| Müzik çalarken 90 s CPU | 0,031 s (16 mantıksal işlemcide ≈ %0,002), 642 K döngü/s |

## Bulgular
1. **SMTC olay güdümlü çalışıyor** (M-01, NF-04). Müzik çalarken bile maliyet çok düşük; oynatıcılar zaman çizelgesini seyrek bildiriyor.
2. **Çoklu oynatıcı (M-05)** yönetici olaylarıyla izlenebiliyor.
3. **`MediaPropertiesChanged` hiç gelmedi.** İki olası neden var:
   - (a) "sonraki şarkı" sonradan açılan Spotify oturumunda yapıldı ve spike yeni oturumlara abone olmuyordu (spike sınırı);
   - (b) bazı oynatıcılar bu olayı güvenilir göndermiyor (bilinen SMTC davranışı).
   **Ürün kuralı:**
   - `SessionsChanged`'de bütün oturumlara yeniden abone olunur;
   - `PlaybackInfoChanged` ve `CurrentSessionChanged`'de de medya özellikleri yeniden okunur;
   - kapak yalnızca değişince yeniden çözülür (ör. küçük bir özet ile karşılaştırma).
4. **İlerleme çubuğu (M-04):** `TimelinePropertiesChanged` seyrek gelir (~19 s). Kayan konum, notch görünürken son konum + oynatma hızı ile yerelde hesaplanmalı. Bu, NF-04'teki "zamanlayıcı yalnızca görünürken" kuralıyla uyumlu.
5. **Olay işleyicileri WinRT iş parçacıklarında çalışır.** Ürün, sonuçları `ng_core::EventBus` ile UI iş parçacığına taşır (mimari kural).
6. Kapak çözme ~16 ms, UI iş parçacığını bloklamamalı. Arka planda çözülüp olayla UI'ya verilir.

## Karar
- M-01/M-02/M-05 için SMTC yolu doğrulandı; **SRS değişikliği gerekmiyor**.
- Ürün kuralları (Faz 1, `ng-mod-media`):
  - yeni oturumlara abone olma,
  - birden fazla olayda yeniden okuma,
  - arka planda kapak çözme,
  - yerel ilerleme hesabı.
- Faz 1 çıkış kapısındaki "Spotify ve tarayıcıyla çalışıyor" maddesi bu kurallarla yeniden test edilecek. O testte `MediaPropertiesChanged` davranışı oynatıcı bazında kaydedilecek.
