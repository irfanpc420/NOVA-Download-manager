# NOVA Download Manager — A-to-Z কোড অডিট রিপোর্ট

- **Repo:** `irfanpc420/NOVA-Download-manager` (public)
- **Head:** `5969af393fd7cbe626ec377e172695c6ac5dae3b` (main, একটাই branch)
- **অডিটের তারিখ:** 2026-12-02
- **HEAD আপডেট (২১:২৪):** অডিটের সময় main ছিল `5969af39`; এরপর main গেছে `dce9abc5e1094abb9ce1d4741963899c5a0f8e32`-এ। Blob-SHA তুলনায় যাচাই করা হয়েছে — **কোডে কোনো বদল নেই**, শুধু docs বদলেছে (`docs/IMPLEMENTATION-PLAN-FOR-MUSE.md` যোগ, `README.md` + `docs/MUSE-TESTER-PROTOCOL.md` আপডেট)। তাই এই রিপোর্টের সব finding বর্তমান HEAD-এর কোডের জন্যও প্রযোজ্য। রিপোর্টের "বাকি কাজ" সেকশন `docs/ROADMAP.md`-এর ধাপ অনুযায়ী লেখা; নতুন Master Plan-এর M0–M8 milestone-এর সাথে মোটামুটি মেলে (M1≈Rust core, M2≈resume, M3≈desktop, M4≈Android, M5≈segmented, M6≈extension, M7≈polish, M8≈release hardening)।
- **অডিটের ধরন:** STATIC অডিট (শুধু কোড পড়ে) — এই VM-এ cargo/rustc নেই, Java নেই (শুধু Node v24)। তাই **কম্পাইল বা টেস্ট চালিয়ে যাচাই করা যায়নি**; নিচের সব finding কোড পড়ে পাওয়া। কম্পাইল/টেস্ট ভেরিফিকেশন এখনো বাকি (শেষ সেকশন দেখুন)।
- **রোল সীমানা:** `docs/MUSE-TESTER-PROTOCOL.md` আর README-র Project roles অনুযায়ী Muse শুধু টেস্ট অপারেটর — এই অডিট **read-only**। রিপো কপি বা GitHub-এ কিছু বদলানো, commit বা push করা হয়নি। এই রিপোর্ট রিপোর বাইরে লেখা।

## সংক্ষিপ্ত সারাংশ

কোডের মান মোটামুটি ভালো — core transfer লজিক যত্ন করে লেখা (redirect revalidation, no-clobber প্রকাশ, Content-Range যাচাই, strong-ETag শুধু, retry backoff)। কিন্তু **প্রজেক্টটা এখনো MVP-র অর্ধেকও শেষ হয়নি, আর সবচেয়ে বড় সমস্যা হলো যাচাই-বাছাই শূন্য**:

- **CI সবসময় লাল** — `cargo fmt --check` ফেল করে বলে `cargo test` কখনো চলেইনি; বর্তমান head-এ CI run-ই হয়নি (0 run)।
- ৭টা unit test কোডে আছে, কিন্তু **একবারও চালানো হয়নি** (CI-তে test step skipped)।
- **High severity finding ৫টা, Medium ১২টা, Low ১৫টা। Critical ০টা** (চলমান কোডে এমন বাগ পাইনি যা ডেটা নষ্ট করে বা ক্র্যাশ করায় — তবে High গুলো নিরাপত্তা আর আটকে-যাওয়া state নিয়ে)।
- Roadmap-এর ৮ ধাপের মধ্যে **আসল কাজ ~৩৫–৪০%** শেষ; Phase 5 (categories, bandwidth, extension) আর Phase 6 (hardening, release) প্রায় শূন্যই।
- README আর ROADMAP নিজেদের সীমাবদ্ধতা নিয়ে মোটামুটি সৎ; কিন্তু ARCHITECTURE.md আর PRODUCT-SPECIFICATION.md-এর কিছু দাবি কোডের সাথে মেলে না (টেবিল দেখুন)।

## Finding সংখ্যা

| Severity | সংখ্যা |
|---|---|
| Critical | 0 |
| High | 5 |
| Medium | 12 |
| Low | 15 |
| **মোট** | **32** |

---

## HIGH severity

### H1 — CI প্রতিটা core commit-এ লাল; unit test কখনো চলেনি; বর্তমান head সম্পূর্ণ unverified
- **ফাইল:** `.github/workflows/rust.yml`, প্রমাণ GitHub Actions API থেকে
- **যা পাওয়া গেছে:** মোট 14টা CI run, **সবগুলো failure**। শেষ 3টা run-এ `cargo fmt --all -- --check` step-এ failure, আর `cargo test --workspace` step **skipped** (fmt ফেল করায় test-এ পৌঁছায়ইনি)। বর্তমান head `5969af39`-এ **0টা run** — কারণ workflow শুধু `core/**`, `Cargo.toml/lock` বা workflow ফাইল বদলালে চলে; head commit সম্ভবত docs-only ছিল।
- **কী ভাঙে:** ৭টা unit test (`resume.rs`-এ ৩টা, `url_policy.rs`-এ ৪টা) কোডে থাকলেও একবারও execute হয়নি। `cargo test` পাস করে কিনা কেউ জানে না। ROADMAP-এর Definition of done ("formatting/lint passes, automated tests pass") পূরণ হয়নি।
- **করণীয়:** `cargo fmt` চালিয়ে ফরম্যাট ঠিক করা, তারপর CI সবুজ করা।

### H2 — SSRF সুরক্ষা নেই: private IP / localhost / cloud metadata endpoint-এ ডাউনলোড করা যায়
- **ফাইল:** `core/src/url_policy.rs:14-27`, `core/src/download.rs:77-84`, `core/src/resume.rs:182-187`
- **যা পাওয়া গেছে:** `validate_download_url` শুধু চেক করে scheme `http/https`, host আছে কিনা, আর embedded credential নেই কিনা। **IP ঠিকানা যাচাই করে না** — `http://169.254.169.254/latest/meta-data/`, `http://localhost:8080/admin`, `http://192.168.1.1/` সব পাস করে। Redirect target-ও একই দুর্বল পলিসি দিয়ে revalidate হয়, তাই redirect দিয়েও internal ঠিকানায় যাওয়া যায়।
- **কী ভাঙে:** কেউ যদি Irfan-কে একটা malicious লিংক দেয় (যেমন `http://169.254.169.254/...`), অ্যাপ সেটা ডাউনলোড করে ফাইলে লিখে দেবে — cloud metadata / internal সার্ভিসের response লোকাল ফাইলে আসতে পারে। `docs/SECURITY-AND-PRIVACY.md` নিজে দাবি করে "Prevent unsafe URL parsing, redirect abuse" — কোড সেটা করে না।
- **করণীয়:** private/reserved IP range (10/8, 172.16/12, 192.168/16, 127/8, 169.254/16, ::1) ব্লক করা; DNS resolve করে IP চেক করা (DNS rebinding-এর জন্য resolve-এর পরের IP-ও চেক করা)।

### H3 — Response-size limit নেই, disk-space check নেই: সার্ভার ডিস্ক ভরিয়ে দিতে পারে
- **ফাইল:** `core/src/download.rs`, `core/src/resume.rs` (কোথাও max size নেই)
- **যা পাওয়া গেছে:** কোনো ফাইলে সর্বোচ্চ size-এর সীমা নেই; ডাউনলোড শুরুর আগে ফাঁকা জায়গা চেক করা হয় না। সার্ভার অসীম byte stream পাঠালে অ্যাপ লিখতেই থাকবে। `docs/SECURITY-AND-PRIVACY.md` দাবি করে "Enforce reasonable connection and transfer timeouts, **response-size policy**" — কোডে response-size policy নেই।
- **কী ভাঙে:** malicious বা ভুল কনফিগার করা সার্ভার ডিস্ক ভরিয়ে ফেলতে পারে; ডিস্ক ফুল হলে মাঝপথে generic I/O error হয়, আগে থেকে actionable warning আসে না। PRODUCT-SPECIFICATION-এর acceptance criteria ("insufficient storage produce actionable errors") পূরণ হয় না।
- **করণীয়:** configurable max-size + ডাউনলোড শুরুর আগে `Content-Length` বনাম free-space চেক।

### H4 — 416 Range Not Satisfiable-এ চিরকাল আটকে যায়; UI থেকে বের হওয়ার রাস্তা নেই
- **ফাইল:** `core/src/resume.rs:238`, `apps/desktop/src-tauri/src/store.rs` (`delete`), `apps/desktop/src/App.tsx` (`removeTask`)
- **যা পাওয়া গেছে:** আংশিক ফাইল আছে আর সার্ভারের ফাইল ছোট হয়ে গেলে (বা offset ফাইলের শেষের বাইরে গেলে) সার্ভার 416 দেয়। কোড সেটাকে শুধু `HttpStatus(416)` error হিসেবে ফেরত দেয় — partial ডেটা মোছে না, নতুন করে শুরু করে না। `is_retryable` 416-কে retryable ধরে না, তাই retry-ও হয় না। UI-তে Resume চাপলে আবার একই 416। আর `delete_download` **শুধু DB row মোছে, লুকানো `.nova-part` / `.nova-meta` ফাইল মোছে না** — তাই রেকর্ড মুছে একই URL আবার দিলেও একই sidecar পাওয়া যায় আর আবার 416। একমাত্র উপায়: হাতে করে destination ফোল্ডারের লুকানো dotfile মুছতে হয়, যা সাধারণ ইউজার জানবে না।
- **কী ভাঙে:** একটা ডাউনলোড চিরস্থায়ীভাবে আটকে যায়; UI-র কোনো বোতামে ঠিক হয় না।
- **করণীয়:** 416 পেলে partial + metadata মুছে byte 0 থেকে restart করা (যেমন `ValidatorChanged`-এ করা হয়), আর `delete_download`-এ sidecar ফাইলও মোছা।

### H5 — Tauri backend CI-তে কম্পাইলই হয় না
- **ফাইল:** `Cargo.toml` (`members = ["core"]`), `.github/workflows/rust.yml`
- **যা পাওয়া গেছে:** workspace member শুধু `core`। `apps/desktop/src-tauri` আলাদা crate, workspace-এর বাইরে। তাই `cargo test --workspace` আর `cargo fmt --all` কোনোটাই `main.rs` / `store.rs`-কে ছোঁয় না। Tauri backend-এর কোড **CI-তে একবারও build হয়নি** — সেখানে syntax/type error থাকলেও ধরা পড়বে না।
- **কী ভাঙে:** ডেস্কটপ অ্যাপের backend সম্পূর্ণ unverified; যেকোনো ভাঙা commit CI সবুজ দেখিয়ে পার হয়ে যেতে পারে (fmt ফেল না করলে)।
- **করণীয়:** `src-tauri`-কে workspace member করা, CI-তে `cargo check -p nova-download-manager` যোগ করা।

---

## MEDIUM severity

### M1 — স্থায়ী sidecar ফাইলনামে `DefaultHasher` ব্যবহার: Rust আপগ্রেডে সব আংশিক ডাউনলোড orphan হবে
- **ফাইল:** `core/src/resume.rs:2, 64-70` (`sidecar_paths`)
- **যা পাওয়া গেছে:** `.নাম.<hash>.nova-part` / `.nova-meta` ফাইলনাম বানাতে `DefaultHasher` (SipHash) ব্যবহার হয়। Rust-এর std ডকুমেন্টেশন স্পষ্ট বলে এই hasher-এর algorithm release-ভেদে বদলাতে পারে, persistent কাজে ভরসা করা যাবে না। একই toolchain-এ hash স্থির থাকে বলে এখন resume কাজ করবে, কিন্তু **Rust আপগ্রেডে hash বদলে গেলে পুরনো সব partial ফাইল খুঁজে পাওয়া যাবে না** — resume নীরবে শূন্য থেকে শুরু হবে, আর orphan `.nova-part` ফাইল জমতে থাকবে।
- **করণীয়:** স্থায়ী hash ব্যবহার করা (যেমন SHA-256 বা xxhash fixed seed)।

### M2 — 206 response-এ Content-Length না থাকলে ডাউনলোড কখনো শেষ হয় না
- **ফাইল:** `core/src/resume.rs:284-285`
- **যা পাওয়া গেছে:** resume করা অংশের দৈর্ঘ্য যাচাই করতে `response_length` (206-এর Content-Length) লাগে। সার্ভার 206-এ Content-Length না পাঠালে `ok_or(ResumeError::InvalidContentRange)` — **সব byte ডাউনলোড হয়ে যাওয়ার পরেও** error হয়, ফাইল publish হয় না। পরের retry-তে offset = মোট দৈর্ঘ্য হয়ে যায়, সার্ভার 416 দেয় (H4-এর আটকে-যাওয়া)।
- **কী ভাঙে:** Content-Length ছাড়া 206 পাঠানো সার্ভার থেকে resume করা ডাউনলোড কখনো complete হয় না।
- **করণীয়:** Content-Length না থাকলে `total_bytes` জানা থাকলে সেটা দিয়ে যাচাই করা, নইলে range যাচাই শিথিল করা।

### M3 — Android-এ filename path traversal: `%2F` decode হয়ে `../` হয়
- **ফাইল:** `apps/android/app/src/main/java/com/nova/downloadmanager/MainActivity.kt:120` (আর retry-তে `row.title` ব্যবহার)
- **যা পাওয়া গেছে:** ফাইলের নাম নেওয়া হয় `uri.lastPathSegment` থেকে। Android-এর `Uri.getLastPathSegment()` **decoded** segment ফেরত দেয় — তাই `https://example.com/..%2Fevil.apk`-এর last segment হয় `../evil.apk`। সেটা `setDestinationInExternalFilesDir(..., fileName)`-এ গেলে অ্যাপের Downloads ফোল্ডারের বাইরের ফাইল overwrite হতে পারে।
- **কী ভাঙে:** crafted লিংক দিয়ে অ্যাপের external files ডিরেক্টরির ভেতরের ফাইল overwrite করা যায়। Scoped storage-এর জন্য ক্ষতি অ্যাপের নিজের ডিরেক্টরির মধ্যেই সীমাবদ্ধ (সিস্টেম ফাইল ছোঁয়া যায় না), তাই Medium।
- **করণীয়:** filename থেকে `/`, `\`, `..` সরিয়ে sanitize করা; `Content-Disposition` থেকেও নাম নিলে একই নিয়ম।

### M4 — Android capability report অসম্পূর্ণ: README/docs যা দাবি করে তার অর্ধেকও নেই
- **ফাইল:** `apps/android/app/src/main/java/com/nova/downloadmanager/MainActivity.kt` (`CapabilityPanel`)
- **যা পাওয়া গেছে:** README দাবি করে runtime-এ API level, permissions, storage access, background restrictions, root availability/grant state — প্রতিটা "Supported / Permission required / Restricted / Unsupported" + কারণসহ দেখাবে। আসল panel-এ শুধু ৪ লাইন: Android API, System download service (**hardcoded "Supported"** — আসলে চেক করা হয় না), Notifications, Root binary indicator। Storage access নেই, background/battery restriction নেই, permission-ভিত্তিক status নেই, কারণ (reason) নেই।
- **করণীয়:** PRODUCT-SPECIFICATION-এর capability vocabulary অনুযায়ী প্রতিটা capability-র আসল status + reason দেখানো।

### M5 — Desktop-এ pause নেই, speed/ETA নেই, categories নেই; 'paused' state শুধু টাইপে আছে
- **ফাইল:** `apps/desktop/src/App.tsx` (`Task` type-এ `"paused"` আছে), `apps/desktop/src-tauri/src/main.rs` (কোথাও "paused" emit হয় না)
- **যা পাওয়া গেছে:** PRODUCT-SPECIFICATION বলে queue-তে queued/running/**paused**/completed/failed/cancelled state থাকবে, আর speed/bytes/total/**ETA** দেখাবে। বাস্তবে pause বোতাম নেই, pause command নেই, speed/ETA UI-তে নেই, categories নেই। সাইডবারের "Queue" আর "Activity" মেনুতে ক্লিক করলে কিছুই হয় না (dead UI)।
- **করণীয়:** pause control (Roadmap Phase 2) আর speed/ETA যোগ করা; dead nav হয় সরানো, নয় কার্যকর করা।

### M6 — Delete শুধু DB row মোছে, ফাইল মোছে না
- **ফাইল:** `apps/desktop/src-tauri/src/store.rs` (`delete`), `apps/desktop/src/App.tsx` (`removeTask`)
- **যা পাওয়া গেছে:** "Remove from history" চাপলে SQLite row মুছে যায়, কিন্তু ডাউনলোড করা ফাইল ডিস্কে থেকে যায়। SECURITY doc-এর "Provide local task deletion and clear-data behavior" পুরোপুরি হয় না; orphan ফাইল জমে।
- **করণীয়:** delete-এ ফাইলও মোছার অপশন (অথবা স্পষ্ট লেখা যে শুধু history মুছছে)।

### M7 — Transfer/read timeout নেই; stalled সার্ভারে ডাউনলোড চিরকাল ঝুলতে পারে
- **ফাইল:** `core/src/resume.rs:180-181`, `core/src/download.rs:76`
- **যা পাওয়া গেছে:** resume পথে `connect_timeout(20s)` আছে কিন্তু `.timeout(Duration::from_secs(0))` মানে মোট timeout **disabled**। read timeout নেই — সার্ভার connection খোলা রেখে ঘণ্টায় ১ byte পাঠালে ডাউনলোড শেষ হয় না, retry-ও trigger হয় না (error-ই আসে না)। `download.rs`-এ connect_timeout-ও নেই। SECURITY doc "reasonable connection and transfer timeouts" দাবি করে।
- **করণীয়:** read/total timeout যোগ করা (যেমন chunk না এলে 60s-এ timeout)।

### M8 — Lockfile / toolchain pin কিছুই নেই: reproducible build অসম্ভব
- **ফাইল:** (অনুপস্থিতি) `Cargo.lock`, `apps/desktop/package-lock.json`, `rust-toolchain.toml`, `apps/android/gradlew` — কোনোটাই রিপোতে নেই
- **যা পাওয়া গেছে:** TECHNICAL-DECISIONS বলে "Pin toolchains and dependencies in lockfiles" — বাস্তবে একটাও lockfile commit করা হয়নি। CI `dtolnay/rust-toolchain@stable` (floating stable) ব্যবহার করে। প্রতিবার build-এ dependency-র নতুন version resolve হতে পারে।
- **করণীয়:** `Cargo.lock` + `package-lock.json` commit করা, `rust-toolchain.toml` যোগ করা, Gradle wrapper যোগ করা।

### M9 — Desktop-এ destination path যাচাই হয় না
- **ফাইল:** `apps/desktop/src-tauri/src/main.rs` (`start_download`: `PathBuf::from(&destination)`)
- **যা পাওয়া গেছে:** frontend থেকে আসা যেকোনো destination string সরাসরি ব্যবহার হয় — parent directory যাচাই নেই, sensitive জায়গা (যেমন home directory-র dotfile) ব্লক নেই। সাধারণত ব্যবহারকারী dialog দিয়ে বাছেন বলে ঝুঁকি কম, কিন্তু command-এর উপর কোনো সীমা নেই; sidecar dotfile-ও যেকোনো parent ডিরেক্টরিতে লেখা হয়।
- **করণীয়:** destination-র parent writable কিনা যাচাই করা; প্রয়োজনে allowlist।

### M10 — Android প্রতি 900ms-এ main thread-এ DownloadManager query করে, lifecycle ছাড়া
- **ফাইল:** `apps/android/app/src/main/java/com/nova/downloadmanager/MainActivity.kt:66-70`
- **যা পাওয়া গেছে:** `LaunchedEffect(Unit) { while (true) { rows = queryDownloads(); delay(900) } }` — অ্যাপ background-এ গেলেও চলতে থাকে; cursor query UI thread-এ হয়। Battery খরচ আর jank-এর কারণ।
- **করণীয়:** `repeatOnLifecycle` + background dispatcher-এ query করা।

### M11 — Google Fonts runtime-এ fetch হয়: local-first/privacy দাবির সাথে সাংঘর্ষিক
- **ফাইল:** `apps/desktop/src/style.css:1` (`@import url('https://fonts.googleapis.com/...')`)
- **যা পাওয়া গেছে:** প্রতিবার অ্যাপ খুললে Google Fonts থেকে font ডাউনলোড হয় (IP Google-কে যায়)। offline থাকলে fallback font-এ চলে, কিন্তু "local-first, no telemetry" প্রজেক্টে third-party request অপ্রয়োজনীয়। CSP-তে `fonts.googleapis.com` allow করা আছে — অর্থাৎ জেনেশুনে রাখা, কিন্তু docs-এ এর উল্লেখ নেই।
- **করণীয়:** font bundle করা (local `@font-face`)।

### M12 — CI শুধু fmt+test, শুধু Ubuntu, শুধু core: clippy/audit/Desktop/Android build কিছুই নেই
- **ফাইল:** `.github/workflows/rust.yml`
- **যা পাওয়া গেছে:** workflow-তে `cargo clippy`, `cargo audit`/`cargo deny`, Tauri build, `npm run build`, Android Gradle build, Windows/macOS matrix — কিছুই নেই। path filter-এর জন্য docs/desktop/android বদলে CI চলেই না।
- **করণীয়:** clippy + audit + সব প্ল্যাটফর্মের build ধাপ যোগ করা।

---

## LOW severity

### L1 — `download_to_path` / `download_to_path_cancellable`-এর কোনো caller নেই (dead public API)
- **ফাইল:** `core/src/download.rs:47,57`, `core/src/lib.rs:8`
- Tauri backend শুধু `download_with_retry` ব্যবহার করে। `download.rs`-এর দুটো public function কোথাও call হয় না, তবু `lib.rs` export করে। এদের আচরণ resume পথের থেকে আলাদা (cancel-এ temp ফাইল মুছে ফেলে, partial রাখে না) — ভবিষ্যতে কেউ ভুল করে ব্যবহার করলে resume হারাবে।
- **করণীয়:** হয় ব্যবহার করা, নয় সরিয়ে দেওয়া।

### L2 — `unreachable!` macro: লজিক বদলালে panic হবে
- **ফাইল:** `core/src/resume.rs:140`
- `max_attempts` normalize করা আছে বলে এখন unreachable সত্যি, কিন্তু ভবিষ্যতে লজিক বদলালে এটা panic। শেষ error return করা নিরাপদ।

### L3 — Redirect ব্লক হলে ভুল error type আসে
- **ফাইল:** `core/src/download.rs:83`, `core/src/resume.rs:186`
- `attempt.stop()` করলে reqwest 3xx response ফেরত দেয়, সেটা `HttpStatus(3xx)` error হয় — `InvalidRedirect` variant থাকলেও সেটা শুধু final-URL চেকের সময় ব্যবহৃত হয়। ইউজারকে "redirect নীতি ভেঙেছে" বদলে "server error 302" দেখায়।
- **করণীয়:** policy violation-এ সরাসরি `InvalidRedirect` error ফেরত দেওয়া।

### L4 — Tauri crate-এ tokio `time` feature declare নেই (feature unification-এর উপর নির্ভরশীল)
- **ফাইল:** `apps/desktop/src-tauri/Cargo.toml` (tokio features শুধু `["sync"]`), `apps/desktop/src-tauri/src/main.rs` (`tokio::time::Instant` ব্যবহার করে)
- core crate `time` feature enable করে বলে এখন কম্পাইল হয়, কিন্তু core-এর feature বদলালে Tauri build রহস্যজনকভাবে ভাঙবে।

### L5 — প্রত্যেক DB call-এ নতুন SQLite connection খোলা হয়
- **ফাইল:** `apps/desktop/src-tauri/src/store.rs:17-21`
- `upsert`/`list`/`delete`/`set_state` প্রতিবার `Connection::open` করে। progress 750ms-এ persist হয় — প্রতিবার open+WAL+close। কাজ করে, কিন্তু অদক্ষ। Connection pool বা একটা shared connection রাখা উচিত।

### L6 — Tauri run error-এ `.expect()` দিয়ে panic
- **ফাইল:** `apps/desktop/src-tauri/src/main.rs:160`
- `run(...).expect("error while running NOVA Download Manager")` — স্ট্যান্ডার্ড টেমপ্লেট, কিন্তু graceful shutdown/error message ভালো হতো।

### L7 — ROADMAP-এর সব checkbox খালি, করা কাজও `[ ]`
- **ফাইল:** `docs/ROADMAP.md`
- Phase 0-র "Product and architecture documentation committed" আর Phase 1-র core কাজ শেষ হলেও checkbox `[ ]`। ট্র্যাকিং হিসেবে ফাইলটা stale।

### L8 — `.gitignore`-এ `*.db` আছে, কিন্তু DB ফাইল `.sqlite3`; `.nova-meta` ignore-এ নেই
- **ফাইল:** `.gitignore`
- ছোট অসামঞ্জস্য; `.nova-meta` sidecar ফাইল git status-এ দেখা দিতে পারে (যদি destination রিপোর ভেতরে হয়)।

### L9 — Android share intent: পুরো `EXTRA_TEXT`-কে URL ধরে
- **ফাইল:** `apps/android/app/src/main/java/com/nova/downloadmanager/MainActivity.kt:57`
- শেয়ার করা লেখায় URL-এর সাথে অন্য কথা থাকলে (যেমন ব্রাউজার থেকে শেয়ার করা টাইটেল+লিংক) `startsWith("http")` ফেল করে। লেখার ভেতর থেকে URL খুঁজে নেওয়া উচিত।

### L10 — `filenameFromUrl` URL-encoded নাম decode করে না
- **ফাইল:** `apps/desktop/src/App.tsx` (`filenameFromUrl`)
- `https://example.com/my%20file.zip` থেকে নাম হয় `my%20file.zip`। `decodeURIComponent` ব্যবহার করা উচিত (try/catch সহ)।

### L11 — Android `usesCleartextTraffic=false` কিন্তু `http://` URL নেওয়া হয়
- **ফাইল:** `apps/android/app/src/main/AndroidManifest.xml`
- DownloadManager সিস্টেম সার্ভিস — অ্যাপের cleartext flag মানে না, তাই http ডাউনলোড চলে। manifest-এর নীতির সাথে আচরণের অসামঞ্জস্য; হয় http ব্লক করা, নয় flag-এর অর্থ docs-এ লেখা।

### L12 — Frontend-এ error ম্যাচিং `"cancelled"` substring দিয়ে
- **ফাইল:** `apps/desktop/src/App.tsx` (`addDownload`, `resumeTask`)
- যেকোনো error message-এ "cancelled" শব্দ থাকলেই state `cancelled` দেখায় — সার্ভারের error-এ ওই শব্দ থাকলে ভুল state। Backend-এর state event-ই সত্যের উৎস হওয়া উচিত।

### L13 — Weak ETag এলে পুরনো strong ETag ধরে রাখা হয়
- **ফাইল:** `core/src/resume.rs` (`new_metadata` বানানোর জায়গা)
- নতুন response-এ weak ETag (`W/"..."`) এলে `strong_etag()` None দেয়, আর fallback-এ পুরনো strong ETag থেকে যায়। সার্ভার representation বদলে ফেললে পুরনো validator দিয়ে resume করার চেষ্টা হবে (সার্ভার 200 দিয়ে restart দেবে বলে নিরাপদ, তবু ভুল metadata)।

### L14 — Android rotation-এ লেখা URL হারিয়ে যায়
- **ফাইল:** `apps/android/app/src/main/java/com/nova/downloadmanager/MainActivity.kt:61`
- `remember` ব্যবহার হয়েছে, `rememberSaveable` নয় — rotation/config change-এ URL ফিল্ড খালি হয়ে যায়।

### L15 — CI-তে clippy / audit / deny নেই (M12-এর সাথে সম্পর্কিত, আলাদা করে উল্লেখ)
- **ফাইল:** `.github/workflows/rust.yml`
- lint আর dependency vulnerability চেকের ধাপ নেই।

---

## ভালো দিক (যা ঠিকঠাক আছে — ফেয়ারনেসের জন্য)

- **Redirect revalidation:** প্রতিটা redirect target আবার `validate_download_url` দিয়ে যায় (`download.rs:77-84`, `resume.rs:182-187`)।
- **No-clobber প্রকাশ:** `persist_noclobber` (download.rs) আর `hard_link` (resume.rs) — থাকা ফাইল কখনো overwrite হয় না।
- **Temp ফাইল destination ডিরেক্টরিতেই:** crash-এ অসম্পূর্ণ ফাইল final নামে আসে না।
- **Length যাচাই:** `Content-Length` বনাম আসল byte মেলানো হয় দুই পথেই।
- **Content-Range যাচাই:** offset/total কঠোরভাবে মেলানো হয়; 200 পেলে কখনো append করা হয় না, শূন্য থেকে restart হয়।
- **Validator:** শুধু strong ETag বা Last-Modified দিয়ে resume; weak ETag বাদ যায় (`strong_etag`)।
- **Retry:** bounded exponential backoff (1s→2s→4s, সর্বোচ্চ 20s), শুধু transient error-এ retry।
- **SQL:** সব query parameterized — injection নেই।
- **Android permission:** শুধু INTERNET + POST_NOTIFICATIONS; `allowBackup=false`, `usesCleartextTraffic=false`।
- **Tauri capability:** শুধু `core:default` + `dialog:allow-save` — ন্যূনতম।
- **কোনো secret, analytics, telemetry নেই** রিপোতে।
- **Docs সৎ:** README নিজে বলে "No build, automated test, package, or physical-device validation has been run yet" — এটা সত্যি।

---

## দাবি বনাম বাস্তবতা

| দাবি (কোথায় লেখা) | অবস্থা | মন্তব্য |
|---|---|---|
| Rust URL policy + typed error (README, ROADMAP) | ✅ আছে | scheme/host/credential চেক আছে; কিন্তু SSRF/IP চেক নেই (H2) |
| Single-stream HTTP transfer, progress, cancel, no-clobber (README) | ✅ আছে | `download.rs` + `resume.rs` — তবে `download.rs`-এর function-এর caller নেই (L1) |
| Validator-backed resume: Range/If-Range, strong ETag/Last-Modified, Content-Range চেক (README) | ✅ আছে (আংশিক দুর্বলতা) | M1 (DefaultHasher), M2 (Content-Length না থাকলে), H4 (416) |
| Bounded retry, exponential backoff (README, ROADMAP Phase 4) | ✅ আছে | `download_with_retry`, max 3 attempt |
| Tauri desktop shell, SQLite history, 3-slot queue (README) | ✅ আছে | Semaphore(3), SQLite, state event — কিন্তু Tauri backend CI-তে build হয় না (H5) |
| Android DownloadManager adapter (README) | ✅ আছে | enqueue/cancel/retry কাজ করে |
| Pause / resume / cancel / retry (PRODUCT-SPEC) | ⚠️ আংশিক | Cancel + resume আছে (desktop), retry আছে (Android); **pause কোথাও নেই** (M5) |
| Speed, ETA দেখানো (PRODUCT-SPEC) | ❌ শুধু docs-এ | bytes/total আছে; speed/ETA কোথাও নেই |
| Categories, queue organize (PRODUCT-SPEC) | ❌ শুধু docs-এ | কিছুই নেই |
| Android capability report: প্রতিটা capability-র status + reason (README, PRODUCT-SPEC FR8) | ⚠️ আংশিক | ৪ লাইনের panel; storage/background/reason নেই (M4) |
| Foreground Service দিয়ে Android transfer (ARCHITECTURE, TECHNICAL-DECISIONS) | ❌ শুধু docs-এ | DownloadManager ব্যবহার হয়; Foreground Service নেই |
| SAF / MediaStore destination (ARCHITECTURE, ROADMAP Phase 3) | ❌ শুধু docs-এ | শুধু `setDestinationInExternalFilesDir` |
| Shared Rust engine Android-এ (ARCHITECTURE) | ❌ শুধু docs-এ | JNI/UniFFI সিদ্ধান্তই pending |
| SQLite-তে validators সংরক্ষণ (ARCHITECTURE Persistence) | ❌ ভুল দাবি | ETag/Last-Modified `.nova-meta` sidecar ফাইলে থাকে, SQLite-তে নয় |
| DB migration (ARCHITECTURE) | ❌ শুধু docs-এ | একটাই `CREATE TABLE IF NOT EXISTS`, migration নেই |
| Response-size policy, transfer timeout (SECURITY) | ❌ শুধু docs-এ | কিছুই নেই (H3, M7) |
| SSRF/unsafe URL প্রতিরোধ (SECURITY objectives) | ❌ শুধু docs-এ | IP চেক নেই (H2) |
| Disk-full / permission / termination স্পষ্টভাবে handle (SECURITY File safety) | ⚠️ আংশিক | error দেখায়, কিন্তু আগে থেকে চেক করে না; 416-এ আটকে যায় (H3, H4) |
| Browser extension (README, ROADMAP Phase 5) | 🔲 শুরুই হয়নি | `apps/extension/` ফোল্ডারটাও নেই |
| Segmented transfer (ROADMAP Phase 4) | 🔲 শুরুই হয়নি | single-stream শুধু |
| Checksum verification (ROADMAP) | 🔲 শুরুই হয়নি | কোথাও hash যাচাই নেই |
| 7 unit test (কোডে আছে) | ⚠️ আছে কিন্তু চলেনি | CI fmt-এ ফেল করে test-এ পৌঁছায় না (H1) |
| CI baseline (ROADMAP Phase 0) | ⚠️ আছে কিন্তু লাল | workflow আছে, 14 run সব failure |

---

## বাকি কাজ — Roadmap ধাপ অনুযায়ী

**Phase 0 — Foundation (~70%):** রিপো, docs, workspace, CI, test protocol আছে। বাকি: CI সবুজ করা (H1), lockfile/toolchain pin (M8), roadmap checkbox আপডেট (L7)।

**Phase 1 — Rust core MVP (~70%):** URL validation, single-stream, progress/cancel/safe publish আছে। বাকি: unit test চালানো + integration fixture (local HTTP server দিয়ে 200/206/416/chunked/slow-stream টেস্ট), SSRF গার্ড (H2), size limit (H3), 416 recovery (H4), timeout (M7), স্থায়ী hash (M1)।

**Phase 2 — Desktop MVP (~60%):** Tauri shell, React UI, add URL, destination picker, queue, cancel, SQLite, restart recovery আছে। বাকি: **pause control**, speed/ETA, Tauri backend-কে workspace/CI-তে আনা (H5), packaging smoke test (Windows/Linux/macOS), dead nav ঠিক করা (M5), delete-এ ফাইল মোছা (M6), keyboard/accessibility smoke test।

**Phase 3 — Android MVP (~45%):** Kotlin/Compose, share intent, URL entry, notification permission, cancel/retry আছে। বাকি: capability inventory সম্পূর্ণ করা (M4), **SAF destination picker**, foreground service, durable app-level history (এখন শুধু DownloadManager-এর record), polling ঠিক করা (M10), filename sanitize (M3), emulator + physical device validation (API matrix)।

**Phase 4 — Reliability (~40%):** retry + resume আছে। বাকি: range probe, **segmented multi-connection transfer**, checksum/integrity verification, recovery টেস্ট।

**Phase 5 — Product features (~0%):** categories, search/filter, bandwidth limit/scheduler, browser extension, localization/accessibility, preferences — কিছুই শুরু হয়নি।

**Phase 6 — Release hardening (~0%):** security review + dependency audit (এই অডিট তার একটা অংশ), OS/API/device compatibility matrix, installer/signing/update strategy, release notes, reproducible build — কিছুই শুরু হয়নি।

**মোটামুটি হিসাব:** Roadmap-এর implementation scope-এর **~৩৫–৪০%** শেষ; যাচাই (build/test/device) **~০%**।

---

## টেস্ট কভারেজের ঘাটতি (TEST-STRATEGY.md অনুযায়ী)

| TEST-STRATEGY-র দাবি | অবস্থা |
|---|---|
| Rust URL parser টেস্ট (scheme, credential, malformed port, fragment, redirect) | ৪টা unit test আছে, **চালানো হয়নি**; redirect টেস্ট নেই; fragment/port টেস্ট নেই |
| HTTP টেস্ট (4xx/5xx, missing length, chunked, slow stream, connection loss) | ০ — কোনো integration test নেই, local HTTP fixture নেই |
| File handling টেস্ট (existing dest, unwritable dir, disk-full, Unicode, long name) | ০ |
| Progress monotonic + unknown total | ০ |
| Cancellation + error cleanup | ০ |
| Range টেস্ট (200 vs 206, malformed Content-Range, changed ETag, ignored Range, If-Range mismatch) | ৩টা unit test আছে (parse + weak ETag), **চালানো হয়নি**; HTTP-level টেস্ট ০ |
| Desktop queue state + persistence + restart recovery | ০ |
| Desktop file picker / notification / packaging per OS | ০ |
| Android API matrix, share intent, foreground service, screen-off/background/death/reboot/battery | ০ |
| SAF revocation, MediaStore | ০ (ফিচারই নেই) |
| Root absent/present/denied/approved | ০ (শুধু indicator চেক আছে) |
| **মোট টেস্ট ফাইল** | **০টা আলাদা টেস্ট ফাইল; ৭টা inline unit test, সব unrun** |

---

## এখনো যা build/test করে যাচাই করতে হবে

এই অডিট শুধু static — নিচের কোনোটাই এই VM-এ করা যায়নি (cargo/rustc নেই, Java নেই):

1. `cargo fmt --all -- --check` — H1-এর প্রমাণ (CI log থেকে পাওয়া), লোকালে re-run করে ঠিক করা।
2. `cargo test --workspace` — ৭টা unit test পাস করে কিনা।
3. `cargo clippy --workspace -- -D warnings` আর `cargo audit` — lint + vulnerability।
4. `cargo check -p nova-download-manager` (Tauri backend) — H5-এর প্রমাণ।
5. `npm run build` (desktop, `tsc --noEmit && vite build`) — React/TS কম্পাইল হয় কিনা।
6. Android Gradle build (`./gradlew assembleDebug` — wrapper নেই, আগে যোগ করতে হবে) + emulator boot।
7. Integration টেস্ট: local HTTP server দিয়ে 200/206/416/chunked/slow-stream/resume-across-restart — H4, M2, M1 যাচাইয়ের জন্য।
8. Physical device (Realme 12x 5G): APK install, share intent, capability panel, background/battery আচরণ।

**সবচেয়ে আগে করা উচিত (পরামর্শ):** H1 (fmt ঠিক করে CI সবুজ করা) → H5 (Tauri-কে workspace/CI-তে আনা) → H4 (416 recovery) → H2 (SSRF গার্ড) → H3 (size limit)। এগুলো ছাড়া release-এর দিকে এগোনো ঠিক হবে না।
