# ساخت راست گفته در ویندوز

برای استفادهٔ معمولی [نصب‌کننده](https://github.com/hamedsabzian/RustGofteh/releases/latest/download/RustGofteh-Setup.exe) کافی است.

## ساخت از سورس

روی ویندوز با PowerShell 7، Git، نسخهٔ پایدار Rust و ابزارهای ساخت ++Visual C شامل Windows SDK، از ریشهٔ مخزن اجرا کنید.

```powershell
rustup target add x86_64-pc-windows-msvc i686-pc-windows-msvc
./packaging/prepare.ps1
cargo test --locked --manifest-path app/Cargo.toml --release --bin RustGofteh
cargo run --locked --manifest-path app/Cargo.toml --release --bin RustGofteh
```

فایل‌های مدل در Git ذخیره نمی‌شوند. اسکریپت آماده‌سازی آن‌ها را از [نسخهٔ ثابت](../THIRD_PARTY.md) دریافت و پیش از ساخت بررسی می‌کند. در بستهٔ کامل سورس انتشار، هر دو فایل در پوشهٔ `models/` موجودند. کد موتور در `vendor/tinyasr/` به همان شکل نسخهٔ مرجع قرار دارد. هنگام ساخت، مدل و تشخیص‌دهندهٔ گفتار در فایل اجرایی قرار می‌گیرند.

## ساخت بسته

از یک نسخهٔ تمیز و ثبت‌شده در Git استفاده کنید. بایگانی سورس از HEAD ساخته می‌شود.

```powershell
./packaging/package.ps1
```

برای زنجیرهٔ GNU از گزینهٔ `-Toolchain gnu` و هدف‌های متناظر Rust استفاده کنید. در نسخهٔ ۱٫۰ از Rust 1.101.0 برای ویندوز GNU استفاده شده است. برای هدف ۳۲ بیتی مسیر GCC مربوط به MinGW-w64 نسخهٔ i686 را با متغیر `CARGO_TARGET_I686_PC_WINDOWS_GNU_LINKER` مشخص کنید. نصب‌کننده با Inno Setup 6.7.3 ساخته می‌شود. اسکریپت بسته‌بندی کامپایلر و ترجمهٔ فارسی را با بررسی SHA-256 دریافت می‌کند.

پوشهٔ `dist/` شامل نصب‌کننده، آرشیو کامل سورس و فایل بررسی است. در GitHub Actions هم گردش کار Windows با اجرای دستی این سه فایل را می‌سازد.

## آزمون و داده‌های محلی

آزمون‌های عادی بارگیری مدل، آغاز جلسهٔ فارسی و انگلیسی، محدودیت تاریخچه و رمزگذاری را بررسی می‌کنند. آزمون‌های نادیده‌گرفته‌شده به فایل‌های صوتی محلی یا دسکتاپ تعاملی نیاز دارند. فایل‌های صوتی شخصی را وارد مخزن نکنید.

تنظیمات، گزارش و در صورت انتخاب کاربر تاریخچه در `%LOCALAPPDATA%\RustGofteh` قرار می‌گیرند. برای کاربران نسخهٔ ۱٫۰٫۰ برنامه از همان پوشهٔ دادهٔ قبلی استفاده می‌کند. گزینهٔ `--hotkey` فقط در همان اجرا میان‌بر ذخیره‌شده را تغییر می‌دهد. برای عیب‌یابی توسعه‌دهنده، گزینهٔ `--dry-run` متن تشخیص‌داده‌شده را در گزارش محلی می‌نویسد. از این گزینه برای محتوای حساس استفاده نکنید.

## Build in English

Use Windows, PowerShell 7, Git, stable Rust MSVC and Visual C++ Build Tools with the Windows SDK. Run the commands above in a clean clone. The first script fetches and verifies the two pinned model files. The second builds x86 and x64 installers as one executable, bundles the committed sources and models, and generates SHA-256 checksums in `dist/`. To build from the complete release archive without Git, use the test and run commands directly. Packaging requires a Git checkout.
