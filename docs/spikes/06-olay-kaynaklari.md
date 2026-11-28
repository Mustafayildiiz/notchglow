# Spike 06: Uçak modu ve Caps/Num Lock olay kaynakları

- **Tarih:** 2026-11-28
- **SRS:** E-04, E-08, E-11, E-05/E-07 (dolaylı), SRS 5.6 olay kaynakları tablosu, 8.3 (klavye izleme riski)
- **Kod:** `spikes/06-olay-kaynaklari/`. Kullanım: `spike-06-events raw|hook [--wait N]`.

## Caps Lock / Num Lock (E-04, E-11)

**Ne denendi:**
- **Raw Input:** `RegisterRawInputDevices` (genel masaüstü / klavye, `RIDEV_INPUTSINK`) → `WM_INPUT`.
- **Alçak düzey kanca:** `SetWindowsHookExW(WH_KEYBOARD_LL)`.
- **Öz test:** `SendInput` ile Caps Lock ×2 ve Num Lock ×2 (her tuş eski durumuna döner), ayrıca hiçbir uygulamanın kullanmadığı F24 ×100.
- Durum, olaydan sonra kendi penceremize gönderilen bir mesajla `GetKeyState(vk) & 1` okunarak alınır.

**E-11'in kodda zorlanması:** `on_key(vk, down)` tek giriş noktasıdır. `VK_CAPITAL` / `VK_NUMLOCK` dışındaki her olay için yalnızca bir atma sayacı artırılır ve fonksiyon hemen döner. Tuş değeri saklanmaz, yazdırılmaz, log'a ya da ağa gitmez. Kanca her olayı `CallNextHookEx` ile iletir; hiçbir tuşu yutmaz.

| Ölçü | Raw Input | WH_KEYBOARD_LL |
| --- | --- | --- |
| Kilit tuşu olayı (4 basış) | 4/4 | 4/4 |
| Gönderimden olaya gecikme | 1,08–1,35 ms | 0,02–0,03 ms |
| Okunan durum doğru mu / test sonunda eski durum geri geldi mi | evet / evet | evet / evet |
| F24 ×100 (aşağı+yukarı) atılan olay | 200 | 200 |
| Atılan olay başına süreç döngüsü | ~374 K* | ~374 K* |

\* `SendInput`'u aynı süreç çağırdığı için bu değer gönderim maliyetini de içeriyor; üst sınır tahminidir (~0,1 ms/olay).

**Karar: Raw Input.**
- LL kanca, UI iş parçacığımızı sistemin klavye girdi zincirine sokar. İş parçacığı meşgulse bütün sistemde yazma gecikir; zaman aşımında kanca sessizce kaldırılır.
- LL kanca antivirüs sezgisellerinde de daha şüpheli görünür (SRS 8.3).
- Raw Input zinciri bloklamaz; 1 ms gecikme bir HUD için önemsiz.
- Her tuş vuruşu süreci kısaca uyandırır. Yazarken çok küçük bir CPU maliyeti oluşur; boşta (girdi yokken) maliyet sıfırdır.
- Raw Input dinleyicisi yalnızca E-04 olay türü ayarlardan açıkken kaydedilir (E-10).

## Uçak modu (E-08)

**Ne denendi:**
- Belgelenmiş: `Windows.Devices.Radios` → `Radio::GetRadiosAsync` + her radyonun `StateChanged` olayı.
- **Yalnızca gözlem** (ürün kararı değil): belgelenmemiş `HKLM\SYSTEM\CurrentControlSet\Control\RadioManagement\SystemRadioState` anahtarı, `RegNotifyChangeKeyValue` ile izlendi.
- Kullanıcı uçak modunu elle açtı, ~12 s sonra kapattı.

| t | Kaynak | Olay |
| --- | --- | --- |
| 0,03 s | Radios | Radyolar: Wi-Fi (On), Bluetooth (On) |
| 37,391 s | kayıt defteri (gözlem) | `SystemRadioState` 0 → 1 |
| 38,298 s | Radios | Wi-Fi → Off |
| — | Radios | **Bluetooth için olay gelmedi** |
| 50,163 s | kayıt defteri (gözlem) | `SystemRadioState` 1 → 0 |
| 50,308 s | Radios | Wi-Fi → On |

**Bulgular:**
1. Belgelenmiş `Radio.StateChanged` çalışıyor ve olay güdümlü, ama yalnızca radyo durumunu verir. Uçak modunda Bluetooth açık kalabiliyor; kullanıcı Bluetooth'u uçak modunda açık tutmayı seçmiş olabilir.
2. Bu yüzden "uçak modu açıldı" ile "kullanıcı Wi-Fi'yi kapattı" belgelenmiş API ile **güvenilir biçimde ayırt edilemiyor**.
3. Belgelenmemiş kayıt defteri anahtarı uçak modunu doğrudan ve ~1 s daha erken bildiriyor. Ancak belgelenmemiş bir sözleşme olduğu için değişmez kural gereği kullanılmaz; kullanılması kullanıcı onayı gerektirir.
4. Wi-Fi ve Bluetooth radyo olayları E-05 / E-07 için doğrudan kullanılabilir.

**Karar (kullanıcı onayı 2026-11-28):** seçenek (a). E-08, belgelenmiş `Radio.StateChanged` ile "kablosuz radyolar kapandı/açıldı" olarak gösterilir. Belgelenmemiş anahtar kullanılmaz. SRS önerisi: E-08 metni buna göre güncellensin.

**Değerlendirilen seçenekler:**
- **(a)** E-08 "uçak modu" yerine "kablosuz radyolar kapandı/açıldı" olarak gösterilir. Belgelenmiş `Radio.StateChanged` kullanılır. **Önerilen.**
- **(b)** Belgelenmemiş kayıt defteri anahtarı izin verilerek kullanılır. Kural istisnası olur.
- **(c)** E-08 bırakılır.

## Ortak
- Uçak modu ve kilit tuşu dinleyicileri olay güdümlüdür; polling yok.
- Spike'ın ölçümünde kilit tuşu durumu `GetKeyState` ile, kendi penceremize gönderilen mesajdan sonra doğru okundu.
