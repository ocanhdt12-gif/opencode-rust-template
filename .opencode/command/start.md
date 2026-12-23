---
description: Start project — chạy LIÊN TỤC chuỗi khởi tạo (đọc spec → brainstorm → design → graph → loop). Tự động chuyển bước, chỉ dừng ở human checkpoint; user không phải gõ lại lệnh.
---

Chạy **Project Start** — chuỗi khởi tạo **chạy liên tục** cho repo vào pipeline.

`$ARGUMENTS`

## Nguyên tắc: TỰ ĐỘNG CHUYỂN BƯỚC (không bắt user gõ lại lệnh)

- Sau khi bước N xong → **tự động** sang bước N+1, **KHÔNG** bảo user gõ `/brainstorm`, `/design`, `/graph`…
- Chỉ **DỪNG** ở **human checkpoint** (duyệt/token confirm/duyệt plan). Tại checkpoint in rõ:
  ```
  ✅ <bước> xong. 👉 Reply "ok" (hoặc "tiếp") để em chạy tiếp bước kế tiếp.
  ```
- User reply "ok" → **chạy tiếp ngay** bước kế tiếp trong cùng mạch, **không** hỏi lại lệnh.
- Bước nào đã có kết quả rồi (spec/design/config/plan) → **dùng lại**, không chạy lại, không hỏi lại.
- Nếu user muốn chạy lại 1 bước → chạy tay lệnh tương ứng (`/brainstorm`, `/design`, `/graph`) — đây là **manual override**, không phải bước bắt buộc trong chuỗi.

## Điều kiện trước khi chạy (kiểm 1 lần)

Luồng gọi binary `opencode-tools` (detect · perms · dispatch · sync). Trước bước 1 chạy `command -v opencode-tools`:
- Có → đi tiếp.
- Không có → build từ chính repo này rồi đưa vào PATH: `cargo build --release && cargo install --path crates/tools`
  (không cài được thì gọi thẳng `./target/release/opencode-tools`). Build lỗi → **DỪNG**, báo user; không tự thay bằng lệnh khác.
- State (`progress.json`, `agents-live.json`) ghi qua chính binary này: `opencode-tools progress …` / `opencode-tools agent-live …` — không cần Node. (Node chỉ cần khi mở dashboard `/dashboard`.)

## Chuỗi (chạy tuần tự, tự chuyển bước)

```
1. ĐỌC SPEC
   ├─ Có SPECIFICATIONS.md rồi  → đọc + dùng luôn
   └─ Chưa có                    → chạy /spec-init (reverse-engineer từ code)
   → gọi subagent `spec-validator` (.opencode/agent/spec-validator.md) cross-check spec vs code/docs
   → PASS → tự chạy tiếp · FAIL → làm rõ rồi validate lại (max 2 vòng), KHÔNG sang bước 2

2. BRAINSTORM   (tự chạy tiếp)
   → .agent/brainstorm.md: clear yêu cầu (skills/brainstorming) → design doc docs/specs/
                          + chốt config → .context/project-config.md
   → ⏸ CHECKPOINT: chờ user approve design  → reply "ok" → tự chạy tiếp

3. DESIGN       (tự chạy tiếp, nếu project có UI)
   → .agent/design.md: design tokens skills/<stack>/design-tokens.md
                       + screen specs .context/design-spec.md + diagram docs/diagrams/
   → ⏸ CHECKPOINT: confirm design tokens    → reply "ok" → tự chạy tiếp

4. GRAPH        (tự chạy tiếp)
   → .agent/graph.md: chia layer + task → tasks/<slug>/layer-{N}-task-{NN}.md
                      + layer-plan diagram docs/diagrams/layer-plan.html
                      + update .context/progress.json
   → ⏸ CHECKPOINT: duyệt layer plan        → reply "ok" → tự chạy tiếp

5. LOOP         (tự chạy tiếp sau khi duyệt plan)
   → .agent/loop.md thực thi task theo layer, SONG SONG (worktree-per-task — xem § Parallel Execution Model)
     → dispatcher: `opencode-tools dispatch plan --layer N` → chia wave
     → mỗi task 1 **git worktree riêng** → spawn N subagent `builder` song song, mỗi con chạy FULL loop
       → PASS → gọi subagent `reviewer` review độc lập → commit trong worktree
       → FAIL → gọi `error-analyzer` → fix → retry (max 3)
     → cả layer xong → **dispatcher tự merge** (không spawn agent con): `merge --layer N` → verify tổng thể → ghi progress.json 1 lần (qua `opencode-tools progress`) → cleanup
   → DevOps (.agent/devops.md) lo git init/CI-CD/deploy ở layer 0 + sau mỗi layer
   → hết layer/phase → `spec-validator` cross-check **chỉ khi** layer có task STRICT / ≥5 task / layer cuối (`.agent/reviewer.md` §Phase Review; còn lại ghi `phase review: skipped`); hết phase → context-manager compact
   → hết LAYER CUỐI (initial build) → `spec-publisher` (.agent/spec-publish.md): sinh/cập nhật
     `spec/test-scope/current.json` (`trigger: initial-build`, scopeVersion +1) + `spec/CHANGELOG.md`
   → ⏸ checkpoint sau mỗi layer → layer 1 → … (Layer N+1 chỉ unlock khi Layer N PASS + user approve)
```

## Agent được gọi trong chuỗi

| Bước | Subagent (`.opencode/agent/`) | Prompt-level (`.agent/`) | Skill |
|---|---|---|---|
| 1. Spec | `spec-init` → `spec-validator` | `spec-init.md`, `spec-validator.md` | `brainstorming`, `superpowers` |
| 2. Brainstorm | — | `brainstorm.md` | `skills/brainstorming/SKILL.md` |
| 3. Design | `design` | `design.md` | `impeccable`, `taste-skill-v2` |
| 4. Graph | `graph` | `graph.md` | `archify` |
| 5. Loop | `builder`, `reviewer` (+ `error-analyzer`; cuối layer cuối: `spec-publisher`) | `loop.md`, `spec-publish.md` | `superpowers`, `ponytail`, `security`, `monitoring` |
| Deploy | — | `devops.md`, `rollback.md` | — |

## Ghi chú
- `/start` = **một** cửa vào cho lần đầu dựng dự án; cả chuỗi tự chạy, user chỉ duyệt ở checkpoint.
- `/spec-init`, `/brainstorm`, `/design`, `/graph` vẫn tồn tại để **chạy tay/chạy lại** khi cần — không bắt buộc trong `/start`.
- Sau khi dự án build xong: user chat yêu cầu/bug bình thường → tự vào agent `change-request` (không cần gõ `/change`), không chạy lại `/start`.
- HARD-GATE: không code trước khi design approve; không chạy layer N+1 trước khi layer N PASS + user approve.
