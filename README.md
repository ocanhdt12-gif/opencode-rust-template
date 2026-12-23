# opencode-rust-template

Phiên bản **Rust** của template dự án opencode. Nó giữ **nguyên vẹn toàn bộ luồng điều phối AI**
của `opencode-project-template` và chỉ đổi phần **machine tooling** + **stack mặc định của project con**
từ Node/React sang **Rust**.

> Trạng thái: **toàn bộ tooling là Rust** (binary `opencode-tools`, 8 lệnh con). Phần duy nhất không phải Rust là
> dashboard **vibe-studio** (UI trình duyệt, TypeScript) — xem [Roadmap](#roadmap).

---

## Mục lục

- [Ý tưởng: hai tầng](#ý-tưởng-hai-tầng)
- [Cài đặt & build](#cài-đặt--build)
- [`opencode-tools` — 8 lệnh con](#opencode-tools--8-lệnh-con)
- [Luồng điều phối AI (`/start`)](#luồng-điều-phối-ai-start)
- [Dùng làm template cho dự án mới](#dùng-làm-template-cho-dự-án-mới)
- [Stack mặc định của project con](#stack-mặc-định-của-project-con)
- [CI/CD · Security · Monitoring](#cicd--security--monitoring)
- [Phát triển & kiểm thử](#phát-triển--kiểm-thử)
- [Cấu trúc thư mục](#cấu-trúc-thư-mục)
- [Quyết định thiết kế](#quyết-định-thiết-kế)
- [Roadmap](#roadmap)

---

## Ý tưởng: hai tầng

Template gồm hai tầng tách biệt. "Chuyển sang Rust" chỉ đụng tầng thứ hai.

| Tầng | Là gì | Đổi sang Rust? |
|------|-------|----------------|
| **A — Điều phối AI** | `AGENTS.md`, `.opencode/agent/*.md`, `.opencode/command/*.md`, `.agent/*.md`, `skills/`, `spec/`, `opencode.jsonc`. Toàn Markdown/config, định tuyến ý định và dẫn dắt agent. | **Không.** Copy nguyên. Luồng `/start → brainstorm → design → graph → loop`, các human checkpoint và mô hình worktree-per-task giữ y hệt. |
| **B — Machine tooling** | Các script thực thi trên máy. Trước là Node `.mjs`. | **Có.** Port thành một binary Rust duy nhất `opencode-tools`. |

Tầng A gọi tầng B qua **CLI + file I/O**. Port B sang Rust mà giữ nguyên hợp đồng đó → cả luồng vẫn chạy.

---

## Cài đặt & build

Cần [Rust](https://rustup.rs) (toolchain `stable`, kèm `clippy` + `rustfmt` — đã khai trong `rust-toolchain.toml`).

```sh
# clone
git clone git@github.com:ocanhdt12-gif/opencode-rust-template.git
cd opencode-rust-template

# build binary tooling
cargo build --release

# binary nằm ở target/release/opencode-tools
./target/release/opencode-tools --help
```

Cho tiện gọi từ bất kỳ đâu, thêm binary vào PATH:

```sh
# cách 1: cài vào ~/.cargo/bin
cargo install --path crates/tools

# cách 2: symlink
ln -s "$PWD/target/release/opencode-tools" ~/.local/bin/opencode-tools
```

---

## `opencode-tools` — 8 lệnh con

Một binary đa lệnh thay cho các script/helper `.mjs` cũ. Mỗi lệnh giữ **đúng CLI contract** (flag, stdout, file sinh ra)
của script nó thay thế, nên tầng A gọi như cũ mà không cần biết đã đổi ngôn ngữ.

```
opencode-tools <command> [options]
```

| Lệnh | Thay cho | Vai trò |
|------|----------|---------|
| `detect` | `detect-profile.mjs` | Dò stack/profile dự án → JSON cho `/brainstorm` |
| `inventory` | `generate-inventory.mjs` | Sinh `docs/generated/inventory.md` |
| `perms` | `apply-verify-permissions.mjs` | Đồng bộ allow-rule của reviewer với verify command |
| `sync` | `template-sync.mjs` | Kéo managed paths mới từ template canonical |
| `dispatch` | `parallel-dispatch.mjs` | Chạy task song song qua git worktree-per-task |
| `agent-live` | `agent-live.mjs` | Ghi `.context/agents-live.json` (agent nào đang làm gì) cho dashboard |
| `progress` | `progress-write.mjs` | Ghi `.context/progress.json` an toàn (atomic, lock, dedupe) |
| `live` | `live-studio.mjs` (hook) | Hook Claude Code: đọc payload stdin → enter/leave nhân vật |

### `detect` — dò profile dự án

Chỉ đọc cây repo (không ghi gì), in gợi ý cho `.context/project-config.md`. Nhận cả Node (npm/pnpm/yarn/bun,
prisma/drizzle) **và** Rust (Cargo.toml → `package_manager: cargo`, verify = cargo).

```sh
opencode-tools detect          # JSON (mặc định)
opencode-tools detect --md     # Markdown dễ đọc
```

### `inventory` — kiểm kê file

Đọc `source_roots` từ `.context/project-config.md`, sinh `docs/generated/inventory.md` (bảng theo đuôi file +
danh sách theo thư mục + git HEAD). Bỏ qua `node_modules`, `target`, `dist`, … Chạy lại bao nhiêu lần cũng ra kết quả nhất quán.

```sh
opencode-tools inventory
```

### `perms` — đồng bộ allow-rule verify

Chỉ sửa block giữa marker `# verify-commands:start` / `# verify-commands:end` trong
`.opencode/agent/reviewer.md` và `spec-validator.md`. **Mặc định dry-run**; thêm `--write` để ghi thật.
Chỉ auto-allow lệnh an toàn (không shell-meta, không git/db phá hoại, không `rm`/`--force`); pattern là **exact**.

```sh
opencode-tools perms            # dry-run (xem trước)
opencode-tools perms --write    # ghi thật
```

### `sync` — đồng bộ với template canonical

Chỉ ghi đè **managed paths** (`AGENTS.md`, `.agent/`, `.opencode/`, `scripts/`, `skills/`). Không đụng code,
spec, docs, `.env`, `tools/`… Nếu managed paths đang có thay đổi **chưa commit** → dừng, không ghi đè.
`managedPaths` rỗng, `.`, tuyệt đối hoặc chứa `..` → **từ chối chạy** (rsync `--delete` lên đó sẽ xoá code project).

```sh
opencode-tools sync                       # đồng bộ dự án hiện tại
opencode-tools sync --project /path/proj  # chỉ định dự án đích
opencode-tools sync --dry-run             # chỉ xem, không ghi
opencode-tools sync --prune               # xoá file template đã bỏ (trong managed paths)
opencode-tools sync --template <git-url>  # đổi nguồn template
opencode-tools sync --no-config           # bỏ qua .template-sync.json
```

### `dispatch` — chạy task song song (worktree-per-task)

Lo phần git/worktree + kiểm tra độc lập + merge an toàn cho loop song song. **Không tự spawn agent**
(việc đó do `.agent/loop.md` điều phối).

```sh
opencode-tools dispatch plan --layer 1                 # chia wave (task trùng file → khác wave)
opencode-tools dispatch setup --task layer-1/task-03   # tạo worktree + branch cho 1 task
opencode-tools dispatch merge --layer 1                # gom branch task về integration branch
opencode-tools dispatch merge --layer 1 --no-verify    # bỏ gợi ý verify
opencode-tools dispatch cleanup --layer 1              # xoá worktree + branch tạm
opencode-tools dispatch status                         # liệt kê worktree + branch wt/*
```

Chế độ **change** (feature/bug) thay `--layer N` bằng `--scope <feature|bug>-<slug> --phase N`.

### `agent-live` — trạng thái agent cho dashboard

Ghi `.context/agents-live.json` (file **chỉ để hiển thị**, `progress.json` mới là nguồn sự thật). Gọi được từ
trong worktree — luôn ghi vào repo chính. Ghi atomic + lock thư mục nên nhiều builder song song không giẫm nhau.

```sh
opencode-tools agent-live enter --agent builder-1 --role builder \
  --task layer-1/task-02 --title "REST API /users" --phase building --worktree .worktrees/layer-1__task-02
opencode-tools agent-live leave --agent builder-1
opencode-tools agent-live clear            # hết layer
```

`--phase` bỏ trống → lấy theo role (reviewer → `review`, merger → `merging`…). Role/phase sai → exit 1.

### `progress` — ghi `progress.json` an toàn

Agent gọi lệnh này thay vì tự viết JSON tay. `completedTasks` luôn là mảng object, tự dedupe, tự gỡ task khỏi
`inProgressTask`/`blockedTasks`. File hỏng (JSON lỗi) → **không ghi đè**, exit 2.

```sh
opencode-tools progress complete --task layer-1/task-02 --review "STRICT PASS" --round 1 [--report <path>]
opencode-tools progress block --task layer-1/task-03 --reason "thiếu API key"
opencode-tools progress in-progress --task layer-1/task-04
opencode-tools progress clear-in-progress
opencode-tools progress set-layer --current 2 --total 5
```

### `live` — hook Claude Code

Khai trong `.claude/settings.json` (`opencode-tools live 2>/dev/null || true`). Đọc payload hook từ stdin rồi
cập nhật `agents-live.json`: `UserPromptSubmit` → chat (Eve) vào · `Stop` → ra · `PreToolUse(Agent|Task)` → subagent
vào · `PostToolUse` → ra (subagent chạy nền thì đợi `SubagentStop`) · `SendMessage` → subagent nền quay lại.
builder/reviewer do loop tự báo nên hook bỏ qua. Không bao giờ in gì hay làm hỏng session (lỗi → exit 0).

```sh
echo '{"hook_event_name":"UserPromptSubmit","session_id":"s1","prompt":"hi"}' | opencode-tools live
opencode-tools live --payload payload.json     # debug từ file
```

---

## Luồng điều phối AI (`/start`)

`/start` là **một** cửa vào để dựng dự án lần đầu. Cả chuỗi tự chạy, chỉ **dừng ở human checkpoint**;
user không phải gõ lại từng lệnh — reply `ok` là chạy tiếp.

```
1. ĐỌC SPEC
   ├─ có SPECIFICATIONS.md → dùng luôn
   └─ chưa có              → /spec-init (reverse-engineer từ code)
   → subagent spec-validator cross-check spec vs code/docs (max 2 vòng)

2. BRAINSTORM            (.agent/brainstorm.md)
   → làm rõ yêu cầu → design doc + chốt .context/project-config.md
     (dùng `opencode-tools detect` để gợi ý profile)
   ⏸ CHECKPOINT: user approve design

3. DESIGN  (nếu có UI)   (.agent/design.md)
   → design tokens + screen specs + diagram
   ⏸ CHECKPOINT: confirm design tokens

4. GRAPH                 (.agent/graph.md)
   → chia layer + task → tasks/<slug>/layer-{N}-task-{NN}.md + layer-plan diagram
   ⏸ CHECKPOINT: duyệt layer plan

5. LOOP                  (.agent/loop.md)
   → `opencode-tools dispatch plan --layer N` chia wave
   → mỗi task 1 git worktree → spawn builder song song (full loop)
       PASS → reviewer review độc lập → commit trong worktree
       FAIL → error-analyzer → fix → retry (max 3)
   → cả layer xong → dispatcher merge → verify tổng thể → cleanup
   → DevOps lo git/CI-CD/deploy; layer cuối → spec-publisher cập nhật spec/CHANGELOG
   ⏸ checkpoint sau mỗi layer (layer N+1 chỉ mở khi layer N PASS + user approve)
```

**HARD-GATE:** không code trước khi design approve; không chạy layer N+1 trước khi layer N PASS + approve.

### Workflow từng bước — agent nào xử lý bước nào

| Bước | Việc | Ai xử lý (subagent) | Prompt-level | Skill | Output | Gate |
|---|---|---|---|---|---|---|
| **0** | Session start / resume | — | `AGENTS.md`, `.agent/blackboard.md` | — | đọc `progress.json` (`activeWorkItem`); đang dở → `/resume` | — |
| **1a** | Dựng spec từ code (nếu chưa có) | **`spec-init`** | `.agent/spec-init.md` | — | `SPECIFICATIONS.md` + `spec/` + `spec/test-scope/current.json` | read-only, chạy 1 lần |
| **1b** | Validate spec vs code/docs | **`spec-validator`** | `.agent/spec-validator.md` | — | report `.context/review-reports/spec-validation.md` | PASS → bước 2 · FAIL → làm rõ, validate lại (max 2 vòng) |
| **2** | Clear yêu cầu + chốt config | — | `.agent/brainstorm.md` | `brainstorming` | design doc `docs/specs/*.md` + `.context/project-config.md` (+ secret → `.env.local`) | ⏸ **approve design** — HARD-GATE: chưa approve không code |
| **3** | Design tokens + screen specs (nếu có UI) | **`design`** | `.agent/design.md` | `impeccable`, `taste-skill-v2`(UI Dioxus/desktop) | `skills/<stack>/design-tokens.md` + `.context/design-spec.md` (+ archify diagram) | ⏸ **confirm tokens** |
| **4** | Chia layer + task (dependency order) | **`graph`** | `.agent/graph.md` | `archify` | `tasks/<slug>/layer-{N}-task-{NN}.md` + `docs/diagrams/layer-plan.html` + `progress.json` (totalLayers/currentLayer) | ⏸ **duyệt plan** |
| **5a** | Implement các task độc lập (+ test, TDD) **SONG SONG** — mỗi task 1 **git worktree riêng**, mỗi `builder` chạy full loop | **`builder`** ×N (task khó: `builder-strong`, opt-in) | `.agent/loop.md` (Parallel Execution Model) + `opencode-tools dispatch` | `superpowers`, `ponytail`, `karpathy-guidelines`, `security`, `monitoring` | code + test (commit trong worktree) | — |
| **5b** | Observe: test / lint / typecheck / build | — | `.agent/loop.md` | — | kết quả verify (cmd từ `project-config`) | FAIL → 5c |
| **5c** | Root cause + fix | (`error-analyzer`) | `.agent/error-analyzer.md` | `superpowers/systematic-debugging` | `.context/error-memory.md` | retry max 3 → `BLOCKED` |
| **5d** | Review độc lập | **`reviewer`** | `.agent/reviewer.md` | `aislop`, `anti-slop`, `open-code-review`, `impeccable` | `.context/review-reports/<feature\|bug>-<slug>-phase-<N>-task-<NN>-round-<R>-review.md` | PASS → 5e · FAIL → về 5a (max 2 vòng) |
| **5e** | Close-out task | — | `.agent/loop.md`, `.agent/FEATURE_WORKFLOW.md` §6 + `.agent/workflows/state-commit.md` §2.8/§5 | — | Doc Impact/Reconcile → `progress.json` → **commit** (1 task = 1 commit) | — |
| **5e-merge** | Gom các task song song → merge về integration branch + verify tổng thể + ghi `progress.json` 1 lần + cleanup worktree | **Dispatcher tự làm** (không spawn agent con) | `.agent/loop.md` (Merge steps) + `opencode-tools dispatch merge/cleanup` + `opencode-tools progress` | — | integration branch layer-N + `progress.json` cập nhật | conflict → task đó chạy lại tuần tự |
| **5f** | Compact context | — | `.agent/context-manager.md` | — | `.context/compressed-summary.md` | mỗi 3 task + hết layer |
| **5g** | Hết layer → review phase | **`spec-validator`** *(conditional)* | `.agent/spec-validator.md` | — | phase report | ⏸ **checkpoint sau mỗi layer** — Layer N+1 chỉ unlock khi Layer N PASS + user duyệt; spec-validator runs only when the layer has a STRICT task / ≥5 tasks / is the last layer (`.agent/reviewer.md` §Phase Review) |
| **5h** | Hết layer cuối (initial build) → bàn giao test-scope | **`spec-publisher`** | `.agent/spec-publish.md` | — | `spec/test-scope/current.json` (trigger: initial-build, scopeVersion +1) + `spec/CHANGELOG.md` | commit kèm close-out |
| **6** | Git init / CI-CD / deploy | — | `.agent/devops.md` + `.agent/devops-rust.md` (+ `.devops/templates/*`) | — | git repo, `.github/workflows/*` (gen **trước** push), deploy staging→prod | ⏸ **approve production deploy** |
| **7** | Rollback khi fail | — | `.agent/rollback.md` | — | tag `layer-N-done`, revert về checkpoint | notify human |

Sau khi dự án build xong, mọi thay đổi đi qua `/change` (agent `change-request`) — **không** chạy lại `/start`.

### Lệnh slash có sẵn (`.opencode/command/`)

| Lệnh | Dùng khi |
|------|----------|
| `/start` | Dựng dự án lần đầu (chạy cả chuỗi) |
| `/spec-init` · `/spec-publish` | Khởi tạo / xuất bản spec |
| `/brainstorm` · `/design` · `/graph` | Chạy tay từng bước (manual override) |
| `/feature` · `/change` | Thêm/sửa/bỏ tính năng qua Change Request |
| `/bug` · `/bug-check` | Điều tra & sửa bug / soi read-only |
| `/resume` | Tiếp tục việc dở từ Run Journal |
| `/dashboard` | Mở Vibe Code Studio (dashboard trực quan) |

---

## Dùng làm template cho dự án mới

```sh
# 1. tạo dự án mới từ template (copy, bỏ .git để init repo riêng)
cp -r opencode-rust-template my-app && cd my-app
rm -rf .git target && git init

# 2. build tooling
cargo build --release && cargo install --path crates/tools   # hoặc thêm vào PATH

# 3. mở trong opencode và chạy
/start
```

Khi template canonical cập nhật, kéo phần managed paths về bằng:

```sh
opencode-tools sync --dry-run    # xem trước
opencode-tools sync              # áp dụng (chỉ đụng AGENTS.md/.agent//.opencode//scripts//skills/)
```

Nguồn sync + managed paths khai ở [`.template-sync.json`](.template-sync.json) (đã trỏ sẵn về `opencode-rust-template`).

```

---

## Stack mặc định của project con

Project sinh từ template này mặc định dùng Rust:

- **Web full-stack:** [Axum](https://github.com/tokio-rs/axum) (backend) + [Leptos](https://leptos.dev) (frontend WASM, SSR + hydrate).
- **Async:** tokio. **Error:** `thiserror` (library) + `anyhow` (binary).
- **Verify mặc định:** `cargo fmt --all --check` → `cargo clippy --workspace --all-targets -- -D warnings`
  → `cargo build --workspace --release` → `cargo nextest run --workspace` (+ `cargo test --workspace --doc`).
- Convention đầy đủ: [`skills/rust-guidelines/SKILL.md`](skills/rust-guidelines/SKILL.md).
- Mẫu cấu hình: [`.context/project-config.rust.md`](.context/project-config.rust.md).

---

## CI/CD · Security · Monitoring

### CI (repo này)

`.github/workflows/ci.yml` có **2 job**, chạy mỗi push/PR:

| Job | Bước |
|-----|------|
| `check` | `cargo fmt --check` → `clippy -D warnings` → `build --release` → `nextest run` → doctests → `machete` (dependency thừa) |
| `security` | `cargo audit` (RustSec advisory) + `cargo deny check` (license/duplicate/nguồn crate) |

### Security (chuẩn hệ Rust)

- **`cargo audit`** — quét lỗ hổng crate theo RustSec advisory DB (tương đương `npm audit`).
- **`cargo deny`** — gate license + duplicate version + nguồn crate; cấu hình ở [`deny.toml`](deny.toml).
  ```sh
  cargo install cargo-audit cargo-deny
  cargo audit && cargo deny check
  ```
- **Dependency cooldown** — [`.cargo/config.toml`](.cargo/config.toml) đặt `registry.global-min-publish-age = "7 days"` (Cargo 1.100+): version crate vừa publish <7 ngày bị resolver bỏ qua, giảm rủi ro bản độc hại bị gỡ sớm.
- Hướng dẫn đầy đủ cho project con (auth/JWT Axum, BOLA/IDOR, secrets, input hardening):
  [`skills/security/rust-security.md`](skills/security/rust-security.md).

### Monitoring (observability)

- `tracing` + OpenTelemetry (OTLP export), health/readiness endpoint Axum, `TraceLayer`, error tracking.
- Hướng dẫn: [`skills/monitoring/rust-monitoring.md`](skills/monitoring/rust-monitoring.md).
- **Monitoring gate** trong CI: project con có web **bắt buộc** có `GET /health` (liveness) + `/ready` (readiness).

### CI/CD cho project con

Khi dựng dự án, DevOps agent dùng [`.agent/devops-rust.md`](.agent/devops-rust.md) để sinh:
- workflow GitHub Actions Rust (check + security + monitoring gate),
- Dockerfile multi-stage (distroless) hoặc binary + systemd cho VPS,
- health check deploy + auto-rollback.

---

## Phát triển & kiểm thử

```sh
cargo fmt --all --check                                   # format
cargo clippy --workspace --all-targets -- -D warnings     # lint (deny warnings)
cargo build --workspace --release                         # build
cargo nextest run --workspace                             # test (51 golden test) — giống CI
cargo test --workspace --doc                              # doctests
cargo machete --with-metadata                             # dependency khai mà không dùng
cargo deny check                                          # license / advisory / nguồn crate
```

Công cụ tuỳ chọn (không nằm trong CI, hướng dẫn chi tiết ở [`skills/rust-guidelines/SKILL.md`](skills/rust-guidelines/SKILL.md) §6):

- **`bacon`** — chạy check/clippy/nextest nền, tự lặp lại khi lưu file. Cấu hình sẵn ở [`bacon.toml`](bacon.toml), các job chạy đúng lệnh CI: `cargo install bacon --locked && bacon`.
- **`cargo-mutants`** — mutation testing, kiểm test có bắt lỗi thật không. Cấu hình ở [`.cargo/mutants.toml`](.cargo/mutants.toml): `cargo mutants -f <file>`. Chậm nên **không** chạy mỗi push.
- **Divan** — benchmark (`cargo bench`) khi cần đo hiệu năng; template **không kèm benchmark mặc định**.

**Golden test** so output của mỗi tool với kỳ vọng từ bản `.mjs` cũ:

| Suite | Số test |
|-------|---------|
| `detect_golden` | 6 |
| `inventory_golden` | 5 |
| `perms_golden` | 8 |
| `sync_golden` | 5 |
| `dispatch_golden` | 9 |
| `live_golden` | 6 |
| `progress_golden` | 7 |
| `util_golden` (config · fsx · clock) | 5 |

CI (`.github/workflows/ci.yml`) chạy đủ các bước trên mỗi push/PR — chạy local trước khi push để khỏi đỏ CI.

Logic thuần (parse, phân loại, chia wave) tách khỏi I/O nên test không cần mạng/git; phần git/rsync là shell-out.

---

## Cấu trúc thư mục

```
opencode-rust-template/
├── Cargo.toml                     # workspace
├── rust-toolchain.toml            # stable + clippy + rustfmt
├── bacon.toml                     # job bacon khớp lệnh CI (tuỳ chọn, dev loop)
├── crates/
│   ├── core/                      # lib: config · detect · inventory · perms · sync · dispatch · live · progress · git · fsx · clock · log
│   │   └── tests/                 # golden test (51)
│   └── tools/                     # bin opencode-tools (8 subcommand)
├── .github/workflows/ci.yml       # fmt + clippy -D warnings + build + nextest + machete · audit + deny
├── docs/ARCHITECTURE.md           # kiến trúc chi tiết
│
│   # ── Tầng A (điều phối AI, copy nguyên từ template gốc) ──
├── AGENTS.md                      # router
├── opencode.jsonc
├── .opencode/{agent,command}/     # 9 agent (builder · builder-strong · reviewer · design · graph · spec-init · spec-publisher · spec-validator · change-request) + 12 command
├── .agent/                        # workflow prompt-level (loop, brainstorm, graph, devops…)
├── skills/                        # skill (gồm rust-guidelines)
├── tools/vibe-studio/             # (không commit — lấy khi cần qua /dashboard) dashboard TypeScript, phần duy nhất không phải Rust
├── spec/  ·  tasks/  ·  .devops/  ·  .claude/
└── .context/
    ├── project-config.rust.md     # mẫu cấu hình Rust stack
    └── …
```

---

## Quyết định thiết kế

1. **vibe-studio giữ TypeScript** — UI trình duyệt. Mọi thứ ghi state cho nó (`agent-live`, `progress`, hook `live`) là Rust.
2. **Web stack mặc định = full-stack Rust** — Axum + Leptos.
3. **Tooling = một binary đa lệnh** `opencode-tools <subcommand>`.
4. **Git = shell-out** tới binary `git` (không libgit2), khớp hành vi bản cũ.
5. **Tên template:** `opencode-rust-template`.

---

## Roadmap

- [x] **Pha 1** — Cargo workspace, `core` lib, `opencode-tools` (6 subcommand), CI, docs.
- [x] **Pha 2** — Port thật 6 tool, mỗi tool có golden test (34 test pass).
- [x] **Pha 3** — Rust-hóa stack project con: `detect` nhận `Cargo.toml`; verify mặc định `cargo …`;
  `skills/rust-guidelines/`; `.context/project-config.rust.md`.
- [x] **Pha 4** — Copy tầng A, rewire 9 file gọi tooling (`node scripts/*.mjs` → `opencode-tools`), smoke test.
- [x] **Pha 5** — Port nốt helper Node: `agent-live.mjs` → `agent-live`, `progress-write.mjs` → `progress`,
  hook `live-studio.mjs` → `live` (ghi state thật); viết nốt stub `config` + `fsx`; worktree hooks trong `dispatch`.
- [ ] **Tùy chọn** — vibe-studio (UI + script sprite) vẫn TypeScript, chưa có kế hoạch port.
```
