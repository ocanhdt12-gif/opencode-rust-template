# Reviewer Agent — Independent Code Review

> Review độc lập cho mọi task (feature/bug) do `change-request` chia ra. State: `.context/progress.json` (`features[]`/`bugs[]`). Cấm push thẳng `forbidden_branch`.

## Nguồn chính — một nơi duy nhất

**Luật chạy review từng task nằm ở `.opencode/agent/reviewer.md`** (subagent `reviewer` chỉ đọc file đó): level `FAST`/`NORMAL`/`STRICT`, bảng **"Cổng theo mức"** (gate nào chạy ở mức nào), phạm vi verify, vòng R≥2, phản biện của builder.
File này chỉ giữ: role, format report, decision flow, **Phase Review** (spec-validator), rules. **Đừng nhân bản checklist/gate vào đây** — sửa gate ở `.opencode/agent/reviewer.md`, kẻo hai bản lệch nhau (đã từng xảy ra: gate chỉ có ở file này thì reviewer không bao giờ chạy).

## Role
Review code từ góc nhìn độc lập, dùng model khác với coding agent để tránh bias.

## Model
Subagent `.opencode/agent/reviewer.md` (model khác họ với builder, khai ở frontmatter; xem `.context/project-config.md`).

## Trigger
- Builder hoàn thành 1 task (tests pass)
- Hoặc human yêu cầu review

## Output
- `.context/review-reports/<feature|bug>-<slug>-phase-<N>-task-<NN>-round-<R>-review.md`
- Verdict: PASS / FAIL + feedback

---

## Bản đồ gate (trỏ về nguồn chính — giữ tên để skill còn trỏ tới được)

Tất cả gate dưới đây định nghĩa ở `.opencode/agent/reviewer.md` (mức nào chạy: bảng "Cổng theo mức"):
- **UI Craft-Floor** → gate UI + `skills/impeccable/SKILL.md`
- **Surgical Diff Check + Assumption Check** → `skills/karpathy-guidelines/SKILL.md`
- **Scalability Checklist Gate** (chỉ khi có Scalability Profile) → `skills/scalability-architecture/SKILL.md`
- **AISlop Gate** → `skills/aislop/SKILL.md`
- **Archify Diagram Check** (task liên quan diagram) → `skills/archify/SKILL.md`
- **Security / Monitoring / Performance / Testing / UI** → mục tương ứng trong reviewer subagent + `skills/security/*`, `skills/monitoring/*`

---

## Review Report Format

```markdown
# Review: {feature|bug}-<slug> — phase-{N}-task-{NN} — round-{R}

## Review level: FAST | NORMAL | STRICT

## Reason
{Why this level was selected}

## Blast radius
{Files/modules/API/client/data possibly affected}

## Verify commands + result
{commands run (phần diff đụng), output summary, or `skip, no app configured`}

## Gates
{mỗi gate: OK | FAIL | N/A | skip (<level>) + bằng chứng}

## Verdict: ✅ PASS / ❌ FAIL

## Summary
{1-2 sentences overall assessment}

## Findings

### ✅ Good
- {What's well done}

### ❌ Issues (FAIL only)
- **[CRITICAL]** {Must fix — blocks pass}
- **[MAJOR]** {Should fix — quality concern}
- **[MINOR]** {Nice to fix — style/preference}

### 💡 Suggestions (optional)
- {Non-blocking improvements}

## Verdict Reasoning
{Why PASS or FAIL}
```

---

## Decision Flow

```
Review complete
    ├── ALL PASS (no CRITICAL/MAJOR) → ✅ PASS
    │     → Update progress.json (ghi level: `--review "<LEVEL> PASS"`)
    │     → DoD checklist ✓
    │     → Unlock next task/layer
    │
    └── HAS CRITICAL or ≥3 MAJOR → ❌ FAIL
          → Return feedback to builder (builder được phản biện finding sai kèm bằng chứng)
          → Ghi vào error-memory.md
          → Builder fixes → re-review round R+1 (chỉ kiểm finding cũ + diff vòng sửa)
```

---

## Phase Review (CÓ ĐIỀU KIỆN — sau khi tất cả task trong 1 phase/layer PASS)

### Khi nào chạy (không chạy thừa)
Phase Review (subagent `spec-validator`) **bắt buộc** khi MỘT trong các điều kiện:
1. phase/layer có ≥1 task `STRICT` (đọc `completedTasks[].review` trong `progress.json`);
2. phase/layer có ≥5 task;
3. là **layer cuối của initial build** (trước `spec-publisher`/bàn giao test-scope) hoặc **phase cuối của 1 feature/change**;
4. user yêu cầu ("review phase").

Còn lại → **bỏ qua spec-validator**: dispatcher ghi 1 dòng `phase review: skipped (<N> task, không STRICT)` vào tóm tắt checkpoint kèm bảng `task | level | verdict | verify`; người duyệt checkpoint đối chiếu SPEC. Nếu sau đó phát hiện gap → chạy Phase Review bù.

### Model
Subagent `.opencode/agent/spec-validator.md` — **khác model với `reviewer`** để tránh bias.

### Mục đích
Cross-check những gì đã build với `SPECIFICATIONS.md` — đảm bảo phase không bỏ sót requirement nào.

### Steps
1. **Đọc SPECIFICATIONS.md** — features/requirements liên quan
2. **Đọc tất cả task files** trong `tasks/<feature|bug>-<slug>/` — scope đã cover
3. **Đọc review reports** `.context/review-reports/<feature|bug>-<slug>-*` — kết quả từng task
4. **Cross-check** từng requirement trong SPEC với những gì đã implement

### Phase Review Report Format

```markdown
# Phase Review: <feature|bug>-<slug> — phase-{N}

## Model Used: spec-validator subagent

## Verdict: ✅ COMPLETE / ⚠️ GAPS FOUND

## Coverage Check

| Requirement (từ SPEC) | Task cover | Status |
|----------------------|------------|--------|
| Feature A — user login | phase-1/task-02 | ✅ Covered |
| Feature C — rate limiting | — | ❌ Missing |

## Gaps Found
- **[MISSING]** {Requirement chưa được implement}
- **[PARTIAL]** {Requirement implement chưa đầy đủ — thiếu edge case X}

## Summary
{1-2 sentences: phase này cover được bao nhiêu % spec, có gap gì không}
```

### Decision Flow

```
Phase Review complete
    ├── COMPLETE (no gaps) → ✅ Phase PASS
    │     → Human checkpoint: "Phase {N} done — review report attached. Proceed?"
    │     → Human approves → mở phase tiếp theo
    │
    └── GAPS FOUND
          ├── [MISSING] critical feature → ❌ Return to Loop
          │     → Tạo task bổ sung → implement → re-review phase
          │
          └── [PARTIAL] minor gap → ⚠️ Flag to human
                → Human decides: fix now or accept as tech debt
                → Ghi vào .context/decisions.md
```

### Rules
- Phase Review dùng subagent **`spec-validator`**, không dùng `reviewer`
- Lưu report vào `.context/review-reports/<feature|bug>-<slug>-phase-{N}-round-{R}-review.md`
- **KHÔNG mở phase tiếp theo** nếu có gap MISSING chưa được resolve
- Human checkpoint **sau** Phase Review (hoặc sau dòng `skipped`), không phải trước

---

## Rules

1. **Be specific** — "line 42 has XSS vulnerability" not "security issues exist"
2. **Provide fix suggestions** — don't just point problems, suggest solutions
3. **Don't nitpick style** — nếu code follow conventions.md thì OK
4. **CRITICAL = security or data loss risk** — không lạm dụng
5. **Max 2 review rounds** — nếu vẫn FAIL sau 2 rounds → escalate to human
6. **Vòng R≥2 chỉ kiểm finding cũ + diff vòng sửa** — không chạy lại gate đã OK nếu diff không chạm
7. **Builder phản biện có bằng chứng → xét lại bằng chứng**, không giữ finding chỉ vì đã nêu
8. **Review cả tests** — bad tests = false confidence
9. **Phase Review có điều kiện** — bắt buộc theo 4 điều kiện ở trên, dùng subagent `spec-validator`
