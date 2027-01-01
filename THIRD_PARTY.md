# سازندگان مدل و اجزای راست‌گفته

راست‌گفته یک برنامهٔ مستقل برای ویندوز، مک و لینوکس است. آموزش مدل و توسعهٔ موتور تشخیص گفتار کار سازندگان زیر است. نسخهٔ ۱٫۲ برنامه از وزن‌های اصلی بدون تغییر استفاده می‌کند.

## مدل گفتار

**[Shenava Rizeh v1.6](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6) — [Reza2kn](https://huggingface.co/Reza2kn)**

- [کارت مدل و شیوهٔ ارجاع](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6/blob/ba40e475ebb59484ef5ffbfdd7cb030848525e34/README.md) · [فایل مدل](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6/blob/ba40e475ebb59484ef5ffbfdd7cb030848525e34/shenava-rizeh-v1.6.tzf) · [کد آموزش](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6/tree/ba40e475ebb59484ef5ffbfdd7cb030848525e34/training) · [مجوز](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6/blob/ba40e475ebb59484ef5ffbfdd7cb030848525e34/LICENSE)
- طبق بخش License and credits در کارت مدل، مجوز GPL-3.0-or-later است. برنامه از مدل کمّی‌شدهٔ TZF بدون KenLM یا وصلهٔ موتور استفاده می‌کند. نتایج آزمون‌های مدل همراه KenLM را نباید به این برنامه نسبت داد.
- مدل پایه و موتور از [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) هستند. معماری Zipformer2 از [k2-fsa/icefall](https://github.com/k2-fsa/icefall) با مجوز Apache-2.0 است. در کارت مدل به داده‌های [YODAS v3 از ESPnet](https://huggingface.co/datasets/espnet/yodas3) با مجوز [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) و خوانش‌های شعر [گنجور](https://ganjoor.net/) اشاره شده است.

این ارجاع‌ها مربوط به مدل داخلی همراه برنامه است. مدل‌هایی که کاربر از روی رایانهٔ خود انتخاب می‌کند در بستهٔ انتشار نیستند و مجوز و شرایط استفادهٔ سازندهٔ خود را دارند.

## موتور و وابستگی‌ها

- [tinyasr](https://github.com/dkaraush/tinyasr/tree/8bdecc4d2bdd3eb53f3c7961372f8b102ea86dd0) از dkaraush، نسخهٔ ثابت [کد موتور](vendor/tinyasr/src) بدون تغییر، با [GPL-3.0-or-later](vendor/tinyasr/LICENSE) و [اجازهٔ تکمیلی مخصوص tinyasr](vendor/tinyasr/LICENSE-EXCEPTION.md). مجوز نسخه‌های دیگر را از شاخهٔ اصلی به این نسخه تعمیم ندهید.
- [Silero VAD v5](https://github.com/snakers4/silero-vad) از Silero Team برای تشخیص وجود گفتار، [MIT](licenses/Silero-MIT.txt). [فایل همراه مدل](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6/blob/ba40e475ebb59484ef5ffbfdd7cb030848525e34/silero_vad.onnx) با فایل دریافت‌شده از tinyasr یکسان است.
- [windows-rs](https://github.com/microsoft/windows-rs) از Microsoft شامل windows-sys، windows-targets و کتابخانه‌های هدف ویندوز، [MIT](licenses/windows-rs-MIT.txt).
- [embedinator](https://crates.io/crates/embedinator) برای منابع ویندوز، [MIT](licenses/embedinator-MIT.txt).
- نصب‌کننده با [Inno Setup](https://jrsoftware.org/isinfo.php) از Jordan Russell و Martijn Laan ساخته می‌شود. [مجوز](licenses/Inno-Setup.txt) · [ترجمهٔ فارسی از پیمان محمدی](https://github.com/jrsoftware/issrc/blob/is-6_7_3/Files/Languages/Unofficial/Farsi.isl)

- پشتیبانی از فایل فشردهٔ مدل با [flate2](https://crates.io/crates/flate2) و وابستگی‌های آن، شامل miniz_oxide، crc32fast، cfg-if، adler2 و simd-adler32 با [مجوزهای MIT](licenses/gzip-MIT.txt).

- رابط مک از SwiftUI و AVFoundation سیستم استفاده می‌کند. در لینوکس GTK 3، PyGObject، python-xlib، ابزارهای PulseAudio و xdotool را مدیر بستهٔ سیستم نصب می‌کند.

- بررسی انتشار گیت‌هاب با [serde_json](https://crates.io/crates/serde_json) و کنترل فایل دانلودی با [sha2](https://crates.io/crates/sha2) انجام می‌شود. [مجوزهای این وابستگی‌ها](licenses/updater.txt) همراه برنامه‌اند. برنامه برای دریافت اطلاعات و فایل از curl سیستم استفاده می‌کند.

## فایل‌های نسخهٔ ۱٫۲

هر دو فایل در [نسخهٔ ثابت مدل](https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6/tree/ba40e475ebb59484ef5ffbfdd7cb030848525e34) موجودند. پیش از ساخت، [اسکریپت دریافت](packaging/prepare.ps1) مقدار SHA-256 را بررسی می‌کند.

| File | SHA-256 |
| --- | --- |
| shenava-rizeh-v1.6.tzf | `df181fd7664592c013d0b8346f41331be16c50ddc7ddea8c38bbc3abe9965fc1` |
| silero_vad.onnx | `f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31` |

## Source and attribution

RustGofteh is an independent desktop client. It embeds the unchanged **Shenava Rizeh v1.6 by Reza2kn**, the **tinyasr engine by dkaraush** and **Silero VAD by the Silero Team**. See the pinned source links, license files and hashes above. The engine and speech model are distributed under GPL-3.0-or-later. The engine's additional permission applies to that component. See [the release](https://github.com/hamedsabzian/RustGofteh/releases) for the corresponding source archive including model files and build scripts.
