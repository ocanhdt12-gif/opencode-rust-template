# Template dự án AI — Rust (web: Axum + Leptos)

Template để làm việc với AI trên một repo Rust (web): AI đọc yêu cầu, chia việc, viết code + test, tự review chéo, rồi **dừng lại cho bạn duyệt** ở những chốt quan trọng.

**Gói gọn trong 3 điều:**

1. Gõ `/start` **một lần** — AI tự chạy cả chuỗi và chỉ dừng ở các chốt cần bạn duyệt (trả lời `ok` để chạy tiếp).
2. Dựng xong → cứ nói yêu cầu/bug **bình thường trong chat**, AI tự đưa vào agent `change-request` (không cần gõ lệnh) và vẫn dừng cho bạn duyệt kế hoạch trước khi code.
3. Việc nào cũng có AI khác (model khác) review độc lập, và **bạn là người chốt cuối**.

> Stack mặc định: Rust full-stack: Axum (backend) + Leptos (frontend WASM); quy ước nằm trong `skills/rust-guidelines/`.

## Mục lục

- 1. Bắt đầu nhanh
- 2. Luồng chạy
- 3. Các agent — làm gì và chạy thế nào
- 4. Review hoạt động thế nào
- 5. Các lệnh
- 6. Chọn model cho từng vai
- 7. Skill (kỹ năng)
- 8. Quy tắc chính
- 9. Bộ công cụ `opencode-tools`
- 10. Sau khi dựng xong: tự vào `change-request` và backlog
- 11. Git và CI/CD
- 12. Đồng bộ template vào dự án đang chạy
- 13. Cấu trúc thư mục

## 1. Bắt đầu nhanh

```bash
# 1. tạo dự án mới từ template
cp -r opencode-rust-template my-app && cd my-app
rm -rf .git target && git init

# 2. build bộ công cụ `opencode-tools` (cần Rust stable: https://rustup.rs)
cargo build --release
cargo install --path crates/tools     # để gọi `opencode-tools` từ bất kỳ đâu

# 3. mở opencode và chạy
opencode
/start
```

Trả lời `ok` ở mỗi chốt để chuỗi chạy tiếp. Muốn dừng/sửa thì nói thẳng ở chốt đó.

> ⚠️ Sau khi sửa file trong `.opencode/` hoặc `opencode.jsonc`, **khởi động lại opencode** — cấu hình không tự nạp lại.

| Tình huống | Làm gì |
|---|---|
| Dự án mới, hoặc chưa có spec | `/start` |
| Đã dựng xong, muốn thêm/sửa/bỏ tính năng, hoặc sửa bug | Cứ nói bằng lời, **không cần gõ lệnh** (muốn xử lý file thay đổi có sẵn thì `/change`) |
| Nghi một khu vực có nhiều lỗi, muốn soi trước | `/bug-check <khu vực>` (chỉ đọc, chưa sửa gì) |
| Phiên làm việc bị ngắt giữa chừng | `/resume` |
| Muốn xem agent nào đang làm gì | `/dashboard` |

## 2. Luồng chạy

Đọc một lần là hiểu toàn bộ. Dấu ⏸ là chốt cần bạn duyệt.

```
/start
 1. Đọc spec .......... có SPECIFICATIONS.md thì dùng; chưa có → /spec-init dựng từ code có sẵn
                        rồi spec-validator kiểm tra spec khớp với code/tài liệu (tối đa 2 vòng)
 2. Brainstorm ........ hỏi cho rõ yêu cầu → tài liệu thiết kế + cấu hình dự án   ⏸ bạn duyệt thiết kế
 3. Design ............ (nếu có giao diện) màu, chữ, khoảng cách, từng màn hình      ⏸ bạn xác nhận
 4. Graph ............. chia việc thành các layer, mỗi layer gồm nhiều task         ⏸ bạn duyệt kế hoạch
 5. Loop .............. làm từng layer (chi tiết bên dưới)                          ⏸ bạn duyệt sau mỗi layer
 6. Deploy ............ git + CI/CD, đưa lên staging → production                  ⏸ bạn duyệt trước khi lên production
```

**Bên trong một layer** (bước 5):

```
Các task độc lập của layer chạy SONG SONG — mỗi task một "git worktree" riêng nên không giẫm chân nhau
  builder   viết code + test (phần quan trọng viết test trước) → chạy kiểm tra cho phần mình sửa
              lỗi?  → error-analyzer tìm nguyên nhân gốc → sửa lại (tối đa 3 lần, quá thì đánh dấu BLOCKED)
  reviewer  (model khác) review độc lập
              PASS  → commit trong worktree của task
              FAIL  → trả lại builder sửa (tối đa 2 vòng, quá thì báo bạn)
Cả layer xong → dispatcher (`opencode-tools dispatch`) gộp các nhánh → chạy kiểm tra tổng thể 1 lần → ghi tiến độ → bạn duyệt
```

**Sau khi dựng xong:** không chạy lại `/start`. Mọi yêu cầu/bug bạn chat sẽ tự vào agent `change-request` (xem mục 10).

## 3. Các agent — làm gì và chạy thế nào

**Bạn không cần gọi từng agent.** Bạn gõ lệnh (hoặc nói yêu cầu bằng lời); `AGENTS.md` nhận diện ý định rồi gọi đúng agent. Mỗi agent con (subagent) chạy trong ngữ cảnh riêng, sạch, nên không bị lẫn việc của nhau.

| Agent | Làm gì | Chạy khi nào |
|---|---|---|
| `builder` | Viết code + test cho đúng **một** task, trong worktree riêng; không làm lố phạm vi; không push/merge | Tự gọi ở bước Loop, nhiều bản chạy song song |
| `builder-strong` | Như `builder` nhưng cho task khó | **Chỉ khi bạn yêu cầu rõ** (opencode sẽ hỏi xác nhận) |
| `reviewer` | Review độc lập, **chỉ báo lỗi, không sửa code**; tự chọn mức `FAST`/`NORMAL`/`STRICT` | Sau khi `builder` xong từng task |
| `spec-validator` | Đối chiếu spec với code/tài liệu; cuối layer kiểm "đã làm đủ spec chưa" | Đầu `/start`; cuối layer (có điều kiện, xem mục 4) |
| `spec-init` | Đọc code có sẵn → dựng `SPECIFICATIONS.md` | `/spec-init`, hoặc tự chạy trong `/start` nếu chưa có spec |
| `design` | Chốt design token + spec từng màn hình | Bước 3 của `/start`, hoặc `/design` |
| `graph` | Chia việc thành layer + task theo thứ tự phụ thuộc | Bước 4 của `/start`, hoặc `/graph` |
| `change-request` | Agent **duy nhất** xử lý mọi thay đổi sau khi dựng xong (tính năng + bug) | **Tự động** khi bạn chat yêu cầu/bug; hoặc `/change`, `/feature`, `/bug` |
| `spec-publisher` | Cập nhật spec + xuất "phạm vi test" cho template test | Tự chạy sau mỗi thay đổi, hoặc `/spec-publish` |

Một số vai chạy ngay trong phiên chính (là file prompt trong `.agent/`, không phải subagent): `error-analyzer` (tìm nguyên nhân gốc khi lỗi), `devops` (git, CI/CD, deploy), `rollback` (quay về mốc `layer-N-done`), `context-manager` (nén ngữ cảnh khi dài), `blackboard` (trạng thái chung — `.context/progress.json` là nguồn sự thật).

**Cách chạy:**

- **Cả chuỗi:** `/start`. **Từng bước bằng tay:** `/brainstorm`, `/design`, `/graph`.
- **Muốn review một việc:** nói "review task ..." — `AGENTS.md` gọi `reviewer` (chỉ đọc, không sửa).
- **Mỗi lần gọi agent**, hệ thống ghi một "nhật ký chạy" vào `.context/runs/` (in `▶ START [agent: ...]` trước, `✅ DONE [agent: ...]` sau) — nên phiên mới (`/resume`) đọc lại và đi tiếp từ chỗ dừng an toàn.
- **Sau khi dựng xong:** cứ chat yêu cầu/bug bình thường — `change-request` tự chạy, không cần lệnh.
- **Xem trực quan:** `/dashboard` mở bảng theo dõi agent/task (chỉ đọc).

## 4. Review hoạt động thế nào

Thiết kế để **kiểm tra đủ nhưng không làm thừa**:

- **Reviewer tự chọn mức:** `FAST` (thay đổi nhỏ, không đụng phần nhạy cảm), `NORMAL` (mặc định), `STRICT` (auth/phân quyền, DB/schema, API dùng chung, thanh toán, bảo mật, cron/webhook, hoặc chưa rõ nguyên nhân). Mức càng cao chạy càng nhiều cổng (bảo mật, chống code cẩu thả, độ dễ đọc, review tự động...); `FAST` rất gọn.
- **Chỉ kiểm tra phần đã sửa.** Không chạy lại lệnh đã PASS khi code không đổi. Toàn bộ test chạy **một lần** ở bước gộp layer.
- **Khi FAIL:** builder tự kiểm từng góp ý — đúng thì sửa, sai thì phản biện kèm bằng chứng (không sửa mù). Vòng 2 chỉ kiểm lại các góp ý cũ + phần vừa sửa. Quá 2 vòng thì báo bạn.
- **Cuối layer**, `spec-validator` chỉ chạy khi layer có task `STRICT`, từ 5 task trở lên, là layer cuối, hoặc bạn yêu cầu; các trường hợp còn lại ghi `phase review: skipped (<lý do>)` trong báo cáo chốt.
- **Báo cáo chốt gửi bạn:** bảng `task | mức | kết quả | kiểm tra` — bạn duyệt rồi mới sang layer sau.
- Cổng lint của reviewer cho Rust là `cargo clippy -D warnings` + `cargo fmt --check`.

## 5. Các lệnh

| Lệnh | Dùng khi |
|---|---|
| `/start` | Dựng dự án lần đầu — chạy cả chuỗi (mục 2) |
| `/spec-init` | Dựng spec từ code có sẵn (chạy 1 lần; `/start` tự gọi nếu thiếu spec) |
| `/brainstorm` · `/design` · `/graph` | Chạy tay từng bước của chuỗi (khi muốn làm lại một bước) |
| `/change` | Xử lý các file thay đổi có sẵn trong `spec/changes/` (chat thường đã tự vào, không cần gõ); `/change --list` xem việc xong/chưa |
| `/feature <mô tả>` | Thêm/sửa/bỏ một tính năng (đi qua `change-request`) |
| `/bug <mô tả>` | Sửa **một** bug đã biết (tìm nguyên nhân gốc trước) |
| `/bug-check <khu vực>` | Soi một khu vực, liệt kê lỗi — chỉ đọc, dừng chờ bạn chọn |
| `/spec-publish` | Xuất spec + phạm vi test cho template test (thường tự chạy) |
| `/resume` | Tiếp tục việc dở từ nhật ký chạy (`/resume feature/<slug>`, `/resume bug/<slug>`) |
| `/dashboard` | Mở dashboard theo dõi agent/task (chỉ đọc) |

## 6. Chọn model cho từng vai

Để tránh thiên vị, **mỗi vai review dùng model khác họ với builder**: `reviewer` khác `builder`, `spec-validator` dùng họ thứ ba nếu có.

1. Chạy `/brainstorm` — nó hỏi model cho từng vai và ghi vào `.context/project-config.md` (mục `models:`).
2. Bỏ comment dòng `model:` trong `.opencode/agent/*.md` tương ứng.
3. **Khởi động lại opencode.**

Chưa làm bước 2–3 thì mọi subagent dùng chung model chính (builder = reviewer) — vẫn chạy được nhưng mất lợi thế review chéo.

## 7. Skill (kỹ năng)

Thư mục `skills/` chứa các bộ hướng dẫn chuyên môn. **Agent tự đọc skill phù hợp với việc đang làm** — bạn không cần gọi. Skill giúp agent làm theo cách chuẩn thay vì tự mò, và cho reviewer một bộ tiêu chí rõ ràng.

| Nhóm | Tác dụng | Hiệu quả chung |
|---|---|---|
| Bảo mật | Checklist và quét lỗi: xác thực, phân quyền, dữ liệu đầu vào, bí mật, thư viện phụ thuộc | Ít lỗ hổng lọt qua review |
| Giám sát | Health check, log có cấu trúc, theo dõi lỗi/hiệu năng | Phát hiện sự cố sớm |
| Chất lượng code | Chống code "AI cẩu thả", code dễ đọc cho cả người và AI, review tự động | Code gọn, dễ bảo trì |
| Kỷ luật làm việc | Debug theo nguyên nhân gốc, test trước, chỉ sửa đúng phạm vi, không làm phức tạp thừa | Ít sửa mò, diff nhỏ, dễ review |
| Làm rõ yêu cầu | Hỏi cho rõ, đề xuất hướng, chốt thiết kế trước khi code | Bớt làm đi làm lại |
| Giao diện | Design token, độ tương phản, spacing cho UI Leptos/desktop | UI nhất quán, đạt chuẩn tối thiểu |
| Sơ đồ | Vẽ kiến trúc/luồng thành sơ đồ, đối chiếu với code | Dễ hiểu, dễ kiểm chứng |
| Tuỳ chọn | Mở rộng quy mô (scalability), pentest | Chỉ dùng khi bạn bật |
| Riêng theo stack | Quy ước code, thư viện, pattern, lỗi hay gặp của stack đang dùng | Code đúng "gu" của stack |

Thêm/sửa skill: tạo `skills/<tên>/SKILL.md` (mô tả ngắn, nêu rõ khi nào dùng) và nối vào bước phù hợp trong `.agent/`.

## 8. Quy tắc chính

- **Chưa duyệt thiết kế thì chưa code.** Layer N+1 chỉ mở khi layer N PASS **và** bạn duyệt.
- **Bug: tìm nguyên nhân gốc trước khi sửa**, phải có bằng chứng tái hiện; không sửa theo triệu chứng.
- **Test trước** với phần quan trọng (đăng nhập, thanh toán, ghi dữ liệu).
- **Chỉ sửa đúng phạm vi task.** Việc đáng làm khác thì ghi ở mục `Ngoài scope` cuối báo cáo, không tự làm.
- **Reviewer và spec-validator chỉ đọc + ghi báo cáo**, không sửa code.
- **Builder không push, không merge, không ghi `progress.json`** — chỉ dispatcher gộp nhánh và ghi tiến độ (tránh tranh chấp khi chạy song song).
- **Commit sau khi reviewer PASS** (1 task = 1 commit). Không push nhánh cấm (`forbidden_branch`, mặc định `main`), không `--force`; tự động push chỉ khi bật `auto_push_after_pass`.
- **Lỗi lặp tối đa 3 lần**, vẫn lỗi thì dừng, đánh dấu BLOCKED và hỏi bạn — không thử lần 4.
- **Mọi thay đổi sau khi dựng xong** đi qua `change-request` (tự động khi bạn chat) và dừng chờ bạn duyệt kế hoạch trước khi code.
- **Bí mật (token, key) để trong `.env.local`**, không commit.
- **Lệnh kiểm tra** (test/lint/typecheck/build) do `/brainstorm` dò và ghi vào `.context/project-config.md`; agent chỉ chạy đúng các lệnh đó, không tự đoán. Mặc định: `cargo fmt --all --check` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo build --workspace --release` → `cargo nextest run --workspace`.

## 9. Bộ công cụ `opencode-tools` (chỉ bản Rust)

Các script phụ trợ của template được gộp thành **một binary Rust** `opencode-tools`. Agent tự gọi khi cần; bạn chỉ cần build một lần (xem mục 1).

| Lệnh con | Dùng để |
|---|---|
| `detect` | Dò stack/profile dự án, gợi ý cấu hình cho `/brainstorm` |
| `inventory` | Kiểm kê file → `docs/generated/inventory.md` |
| `perms` | Đồng bộ quyền chạy lệnh kiểm tra cho reviewer/spec-validator (mặc định chỉ xem trước, thêm `--write` mới ghi) |
| `sync` | Kéo bản mới của template vào dự án (xem mục 12) |
| `dispatch` | Chia task song song theo git worktree (`plan` · `setup` · `merge` · `cleanup`) |
| `agent-live` | Ghi trạng thái "agent nào đang làm gì" cho dashboard |
| `progress` | Ghi `.context/progress.json` an toàn (atomic, có khoá) |
| `live` | Hook cho Claude Code (hiển thị agent trên dashboard) |

Xem chi tiết: `opencode-tools --help`, `opencode-tools <lệnh> --help` và `docs/ARCHITECTURE.md`.

**Kiểm thử bản thân template** (chạy trước khi push; CI chạy đúng các bước này):

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace        # hoặc: cargo test --workspace
cargo deny check                     # license / lỗ hổng / nguồn crate
```

CI (`.github/workflows/ci.yml`) chạy mỗi push/PR: job `check` (fmt, clippy, build, test, tìm dependency thừa) và job `security` (`cargo audit` + `cargo deny`). Crate vừa phát hành dưới 7 ngày bị bỏ qua (xem `.cargo/config.toml`) để giảm rủi ro chuỗi cung ứng.

## 10. Sau khi dựng xong: tự vào `change-request` và backlog

Từ lúc dựng xong, bạn **cứ nói yêu cầu/bug bình thường** — không cần gõ lệnh. Mọi yêu cầu tự đi qua agent `change-request`:

1. **Phân loại:** `BUG` · `ADDITIVE` (thêm) · `MODIFY` (sửa) · `REMOVE` (bỏ).
2. **Spec delta:** thay đổi so với spec hiện tại; `spec-publisher` cập nhật spec + phạm vi test.
3. **Chia phase/task**, bạn duyệt kế hoạch.
4. **Build + review** như trong layer (mục 2, 4).
5. **Đóng việc:** cập nhật tài liệu, ghi tiến độ, commit, lưu trữ file thay đổi.

**Tự ghi backlog và chạy luôn:** khi bạn chat yêu cầu/bug, agent tự ghi một dòng vào `spec/changes/BACKLOG.md` (`in_progress`) + tạo file thay đổi `spec/changes/<ngày>-<slug>.md`, rồi xử lý ngay; **vẫn dừng ở bước bạn duyệt kế hoạch** trước khi code. Yêu cầu mơ hồ thì nó hỏi 1 câu, không tự bịa. `/change` chỉ cần khi muốn xử lý các file `pending` có sẵn (viết tay/còn tồn); `/change --list` xem việc nào xong/chưa. Trạng thái: `pending → in_progress → done | blocked`.

**Vòng test:** mỗi thay đổi để lại `spec/test-scope/current.json` — template test dùng nó để tự sinh và chạy test.

## 11. Git và CI/CD

- **Mặc định commit thẳng vào `target_branch`** (khai trong `.context/project-config.md`). Nhánh `feature/...` hoặc `bug/...` và PR chỉ khi bạn yêu cầu rõ.
- Quyền chạy lệnh git/shell được chặn cứng trong `opencode.jsonc` (cấm push `main`, cấm `--force`...).
- Agent `devops` đọc thêm `.agent/devops-rust.md` để sinh: workflow GitHub Actions cho Rust (check + security + kiểm tra health), Dockerfile nhiều tầng (distroless) hoặc binary + systemd cho VPS, health check khi deploy và tự rollback. Mẫu nằm trong `.devops/templates/`.
- Token git/deploy để trong `.env.local` (đã gitignore).

## 12. Đồng bộ template vào dự án đang chạy

Dự án là **bản sao** của template. Khi template có thay đổi (agent, lệnh, skill, quy tắc mới), kéo phần của template về bằng một lệnh — **không đụng code, spec, tài liệu hay cấu hình của bạn**:

```bash
opencode-tools sync          # chạy trong thư mục dự án
# hoặc từ nơi khác:
opencode-tools sync --project /đường/dẫn/dự-án
```

- **Chỉ ghi đè:** `AGENTS.md`, `.agent/`, `.opencode/`, `scripts/`, `skills/`.
- **Không đụng:** code, `SPECIFICATIONS.md`, `docs/`, `spec/`, `tasks/`, `.context/`, `.devops/`, `.env*`, `README.md`, `opencode.jsonc` (chỉ báo nếu lệch).
- **An toàn:** dừng nếu các thư mục trên đang có thay đổi chưa commit; mọi thay đổi nằm trong git nên hoàn tác được.
- Tuỳ chọn: `--dry-run` (xem trước) · `--prune` (xoá file template đã bỏ) · `--template <git-url>` (nguồn khác). Cấu hình riêng (nếu cần) ở `.template-sync.json`.
- Sau khi đồng bộ, **khởi động lại opencode**.

## 13. Cấu trúc thư mục

```
AGENTS.md             ← "bộ não" điều phối: nhận diện ý định, quyết định gọi agent nào (luôn được nạp)
opencode.jsonc        ← phân quyền (vd `builder-strong` phải hỏi trước, cấm push nhánh chính)
SPECIFICATIONS.md     ← spec chuẩn của dự án (dựng bởi /spec-init)
.opencode/agent/      ← các subagent (builder, reviewer, spec-validator, ...)
.opencode/command/    ← các lệnh slash (/start, /change, ...)
.agent/               ← quy trình chi tiết: loop, brainstorm, graph, reviewer, devops, rollback...
skills/               ← kỹ năng chuyên môn agent tự đọc khi cần (mục 7)
spec/                 ← thay đổi (spec/changes/), phạm vi test (spec/test-scope/)
tasks/                ← task đã chia (layer-N-task-NN.md; feature-/bug-... sau khi dựng xong)
docs/                 ← tài liệu dự án (BRD, thiết kế, API, ERD...) — thả vào, agent tự phân loại
.context/             ← trạng thái và cấu hình: project-config.md, progress.json, nhật ký chạy, báo cáo review
.devops/              ← mẫu CI/CD và deploy
crates/               ← mã Rust của bộ công cụ `opencode-tools` (core + tools)
Cargo.toml · rust-toolchain.toml · deny.toml   ← cấu hình workspace, toolchain, kiểm tra license/lỗ hổng crate
```
