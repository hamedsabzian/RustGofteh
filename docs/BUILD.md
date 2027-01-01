# ساخت راست‌گفته در ویندوز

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

پوشهٔ `dist/` شامل نصب‌کنندهٔ خودکار و دو نصب‌کنندهٔ جداگانهٔ x64 و x86، آرشیو کامل سورس و فایل بررسی است.

## آزمون و داده‌های محلی

آزمون‌های عادی بارگیری مدل، آغاز جلسهٔ فارسی و انگلیسی، محدودیت تاریخچه و رمزگذاری را بررسی می‌کنند. آزمون‌های نادیده‌گرفته‌شده به فایل‌های صوتی محلی یا دسکتاپ تعاملی نیاز دارند. فایل‌های صوتی شخصی را وارد مخزن نکنید.

تنظیمات، گزارش و در صورت انتخاب کاربر تاریخچه در `%LOCALAPPDATA%\RustGofteh` قرار می‌گیرند. برای کاربران نسخهٔ ۱٫۰٫۰ برنامه از همان پوشهٔ دادهٔ قبلی استفاده می‌کند. گزینهٔ `--hotkey` فقط در همان اجرا میان‌بر ذخیره‌شده را تغییر می‌دهد. برای عیب‌یابی توسعه‌دهنده، گزینهٔ `--dry-run` متن تشخیص‌داده‌شده را در گزارش محلی می‌نویسد. از این گزینه برای محتوای حساس استفاده نکنید.

## Build in English

Use Windows, PowerShell 7, Git, stable Rust MSVC and Visual C++ Build Tools with the Windows SDK. Run the commands above in a clean clone. The first script fetches and verifies the two pinned model files. The second builds three Windows installers, bundles the committed sources and models, and generates SHA-256 checksums in `dist/`. To build from the complete release archive without Git, use the test and run commands directly. Packaging requires a Git checkout.


## ساخت در GitHub Actions

در صفحهٔ Actions گردش کار **RustGofteh desktop** را انتخاب کنید و از شاخهٔ main گزینهٔ Run workflow را بزنید. بدون انتخاب draft همهٔ بسته‌ها در Artifacts قرار می‌گیرند. برای ایجاد پیش‌نویس انتشار جدید، نسخه را در Cargo.toml و Cargo.lock و app.manifest و setup.iss هماهنگ کنید، یادداشت همان نسخه را در docs/releases قرار دهید و draft را روشن کنید. مرحلهٔ انتشار بعد از آزمون همهٔ سیستم‌ها فایل‌های نصب، سورس و SHA-256 را به پیش‌نویس می‌فرستد. اگر عنوان آخرین کامیت ارسالی به main با عبارت `Prepare release v` آغاز شود، پیش‌نویس خودکار ساخته می‌شود. انتشار عمومی از بخش Releases انجام می‌شود.

## macOS and Linux builds

Run packaging/prepare.ps1 with PowerShell 7 to fetch and verify both models, or use the complete source archive. On macOS 15 with Xcode and stable Rust, install the aarch64-apple-darwin and x86_64-apple-darwin Rust targets and run `bash packaging/macos.sh`. This builds and checks a universal ad hoc signed DMG. On Ubuntu 22.04 with Rust and dpkg, run `cargo build --locked --release --manifest-path app/Cargo.toml --bin rustgofteh-engine` followed by `bash packaging/linux.sh` for the host architecture. The [workflow](../.github/workflows/desktop.yml) lists test dependencies and exact commands. Use a fresh desktop runner for installer tests.

## Update checks

The updater uses system curl over HTTPS and downloads no executable until requested. System curl is required for in-app checks. Older Windows installations without curl can still use the release page. The Rust tests use local metadata fixtures by default. To exercise HTTPS, the native package selection and validation with a real public download, run the following from a prepared checkout. It temporarily downloads the current installer and never launches it.

```sh
cargo test --release --locked --manifest-path app/Cargo.toml --bin rustgofteh-engine update::tests::public_release -- --ignored --nocapture
```

Keep release tags in vMAJOR.MINOR.PATCH form and retain the existing asset names. The installer must have a GitHub SHA-256 digest. A matching digest checks integrity against GitHub metadata, without establishing independent publisher identity.
