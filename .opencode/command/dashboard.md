---
description: Mở dashboard trực quan Vibe Code Studio (văn phòng pixel isometric 2.5D, PixiJS) xem agent nào đang build/review và task nào ở TODO/REVIEW/DONE. Chỉ ĐỌC, không đụng loop.
---

Chạy **Vibe Code Studio** — văn phòng pixel isometric 2.5D (PixiJS) xem trạng thái build loop.

`$ARGUMENTS`

## Chạy

Template Rust **không kèm** `tools/vibe-studio/` (~95MB asset, UI TypeScript). Lần đầu lấy từ template web
(thư mục đã nằm trong `.gitignore`):

```bash
# lần đầu — lấy vibe-studio về tools/
git clone --depth 1 git@github.com:ocanhdt12-gif/opencode-project-template.git /tmp/opt \
  && cp -r /tmp/opt/tools/vibe-studio tools/ && rm -rf /tmp/opt

cd tools/vibe-studio
npm install        # lần đầu
npm run dev
```

State do `opencode-tools agent-live` / `opencode-tools progress` ghi (Rust, có sẵn trong binary). Node chỉ cần cho chính vibe-studio.

Mở **http://localhost:5173/studio.html** (cổng bận thì Vite tự nhảy 5174… — xem dòng `Local:`).
Server nghe `0.0.0.0` nên máy khác cùng LAN mở được bằng `http://<ip-máy>:5173/studio.html`.

Đèn **LIVE** xanh = đọc được file. Hiện **NO FILE** = sai đường dẫn hoặc project chưa ghi file lần nào —
mở `http://localhost:5173/state.json` để xem studio đang tìm file ở đâu (trường `file`).

## Dashboard là gì

Trang **độc lập, chỉ đọc** ở `tools/vibe-studio/`. Không ghi, không sửa, không can thiệp loop.

- **Scene văn phòng pixel**: mỗi agent active = 1 nhân vật (mapping role → nhân vật trong `src/live-state.ts`).
  Builder (Nova/Orion/Lyra/Vega/Atlas/Comet) ngồi khu Coding; reviewer (Sage/Iris/Juno/Echo) khu Review;
  merger + chat + general-purpose/claude-code-guide = Eve; dispatcher/change-request/graph/plan = Theo;
  spec-init/spec-validator/spec-publisher = Oracle; design = Pixel; error/bug = Sherlock; idle ngồi khu nghỉ.
- **Task board** + header: Layer, Phase, TODO/REVIEW/DONE, số task, số agent.

## Nguồn data (read-only)

Studio đọc 2 file mà loop đã ghi sẵn (đường dẫn khai trong `tools/vibe-studio/studio.config.json`,
mặc định trỏ `../../.context/`):

1. **`.context/agents-live.json`** → agent/role/phase/task/title (do loop ghi qua `opencode-tools agent-live`).
2. **`.context/progress.json`** → task board, layer, completed/blocked (do dispatcher ghi qua
   `opencode-tools progress`). Trường mở rộng `tasks` (danh sách toàn bộ task) giúp cột TODO hiện đủ.

Thiếu `agents-live.json` → đèn **NO FILE**, scene vẫn chạy nhưng không nhân vật nào "làm việc".
Thiếu `progress.json` → board trống, phần scene + agents vẫn bình thường. Studio **không crash**.
Poll `pollMs` (mặc định 2000ms) khai trong `studio.config.json`.

## Ghi state — loop làm, không phải anh

Ghi qua binary `opencode-tools` (Rust; ghi atomic + lock, gọi được từ trong worktree — luôn ghi vào repo chính):

```bash
# builder nhận task
opencode-tools agent-live enter --agent builder-1 --role builder \
  --task layer-1/task-02 --title "REST API /users" --phase building \
  --worktree .worktrees/wt/layer-1__task-02

# dispatcher/loop tự khai báo
opencode-tools agent-live enter --agent dispatcher --role dispatcher --phase orchestrating

# role khác cũng được (ROLES đầy đủ): change-request|spec-validator|spec-publisher|design|graph|
# general-purpose|claude-code-guide|builder-strong. Không truyền --phase thì lấy phase mặc định theo role.
opencode-tools agent-live enter --agent oracle-1 --role spec-validator   # → phase review

# builder PASS → release builder + reviewer nhận task
opencode-tools agent-live leave --agent builder-1
opencode-tools agent-live enter --agent reviewer-1 --role reviewer \
  --task layer-1/task-02 --title "REST API /users" --phase review

# reviewer PASS → release reviewer; bước merge bắt đầu / xong layer
opencode-tools agent-live leave --agent reviewer-1
opencode-tools agent-live enter --agent merger --role merger --phase merging
opencode-tools agent-live clear

# progress.json (dispatcher ghi 1 lần/layer)
opencode-tools progress complete --task layer-1/task-02 --review "STRICT PASS" --round 1
opencode-tools progress block --task layer-1/task-03 --reason "..."
opencode-tools progress set-layer --current 2 --total 5
```

> **Claude Code tự báo danh (không cần gọi tay):** `.claude/settings.json` gọi `opencode-tools live` ở các hook
> `UserPromptSubmit`/`Stop`/`PreToolUse(Agent|Task|SendMessage)`/`PostToolUse(Agent|Task)`/`SubagentStop` → tự
> `enter`/`leave` cho chat (Eve) và subagent. builder/builder-strong/reviewer KHÔNG qua hook (loop tự lo), tránh trùng
> nhân vật. Subagent chạy nền chỉ leave khi `SubagentStop`. Hook không bao giờ làm hỏng session (lỗi → im lặng, exit 0).
> Cần `opencode-tools` trong PATH (`cargo install --path crates/tools`). opencode chưa có cơ chế hook tương đương.
```

`agents-live.json` là **file DISPLAY**, không phải source of truth — `progress.json` vẫn là chính.
Mất file không ảnh hưởng loop. Cả 2 file nằm trong `.gitignore`.

## Lưu ý

- vibe-studio cần **Node 20+** (UI TypeScript — phần duy nhất không phải Rust). Lần đầu phải `npm install` (Vite + PixiJS).
- Đây là tool quan sát, hoàn toàn tách khỏi logic loop/build. Không cần restart khi đổi file state
  (Vite đọc file mới mỗi request).
