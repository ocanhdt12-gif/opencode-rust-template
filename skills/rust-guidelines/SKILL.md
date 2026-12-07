---
name: rust-guidelines
description: "Convention code Rust cho project con sinh từ opencode-rust-template. Dùng trong Phase 4 Loop khi viết/sửa code Rust và Phase 5 Review khi review diff Rust. Bao gồm: layout workspace, error handling (thiserror/anyhow), async (tokio), web fullstack Axum + Leptos, test layout, và verify commands chuẩn (cargo fmt/clippy/test)."
---

# Rust Guidelines — Convention cho project con (Rust)

Project sinh từ `opencode-rust-template` mặc định dùng Rust. Skill này giữ các quy ước để code Rust nhất quán, an toàn, dễ review. Áp dụng khi **viết/sửa** (Phase 4 Loop) và **review** (Phase 5).

> Stack mặc định cho web: **Axum** (backend) + **Leptos** (frontend WASM). Tooling template: **shell-out git**, 1 binary `opencode-tools`.

## 1. Layout

- **Cargo workspace** ngay cả khi mới 1 crate — dễ tách sau.
  ```
  Cargo.toml            # [workspace] members, [workspace.dependencies]
  crates/
    core/               # domain + logic thuần, không I/O nặng → dễ test
    <bin>/              # binary(s): axum server, cli…
    web/                # (nếu có UI) Leptos app
  ```
- Dependency version khai ở `[workspace.dependencies]`, crate con dùng `foo.workspace = true`. Một nguồn version duy nhất.
- **Dependency cooldown** (`.cargo/config.toml`, Cargo 1.100+): crate/version publish < 7 ngày bị resolver bỏ qua (trừ bản đã có trong `Cargo.lock`). `cargo add`/`update` ra version cũ hơn mới nhất là **đúng chủ đích** — đừng gỡ config. Cần gấp bản vá CVE: `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow cargo update -p <crate>` và ghi lý do vào commit.
- Module theo tính năng, không theo loại (`user/`, không `models/ handlers/`). Mỗi file một trách nhiệm rõ.

## 2. Error handling

- **Library crate** (`core/`): dùng `thiserror` — định nghĩa enum lỗi cụ thể, cho caller match được.
  ```rust
  #[derive(Debug, thiserror::Error)]
  pub enum StoreError {
      #[error("not found: {0}")]
      NotFound(String),
      #[error(transparent)]
      Io(#[from] std::io::Error),
  }
  ```
- **Binary / app** (`main`, handler): dùng `anyhow::Result` + `.context("…")` để thêm ngữ cảnh.
- **Không** `unwrap()`/`expect()` trên đường chạy thật. Chỉ chấp nhận trong test, hoặc khi invariant được chứng minh (kèm comment lý do).
- **Không** `panic!` để xử lý lỗi dự kiến — trả `Result`.

## 3. Async (tokio)

- Runtime: `#[tokio::main]` cho binary; `#[tokio::test]` cho test async.
- Không block trong async: dùng `tokio::fs`, `tokio::time::sleep`; việc CPU nặng → `tokio::task::spawn_blocking`.
- Giữ `Send + 'static` cho future spawn qua `tokio::spawn`.
- Timeout cho I/O mạng: `tokio::time::timeout`.

## 4. Web — Axum + Leptos

- **Axum**: router mảnh, handler nhận `State`/extractor, trả `impl IntoResponse`. State chia sẻ bọc trong `axum::extract::State<Arc<…>>`.
- Lỗi handler: một `AppError` impl `IntoResponse` (map sang status code) — đừng để `?` làm panic.
- **Leptos**: ưu tiên **SSR + hydrate** cho trang cần SEO/tốc độ tải; component thuần, signal cho state. Server function (`#[server]`) cho call backend thay vì tự viết fetch.
- Chia `web` (Leptos) và `api`/`server` (Axum) rõ; chung type qua crate `core` (dùng `serde` cho DTO).

## 5. Style & an toàn

- `cargo fmt` là chuẩn format duy nhất — không tranh luận tay.
- `cargo clippy -- -D warnings` phải sạch. Sửa gốc; chỉ `#[allow(...)]` kèm comment lý do khi clippy sai thật (vd so sánh phức hợp).
- Public API có doc-comment `///` nêu mục đích + invariant.
- Tránh `unsafe`. Nếu buộc phải dùng → block nhỏ nhất + comment `// SAFETY:` chứng minh.
- `clone()` khi cần cho rõ ràng; đừng tối ưu sớm bằng lifetime rối.

## 6. Test layout

- **Unit test**: `#[cfg(test)] mod tests` cuối file, cạnh code nó test.
- **Integration/golden test**: `tests/<ten>.rs` ở crate root — test qua public API, giống cách tool này test port (so output với kỳ vọng).
- Test thuần (không I/O) ưu tiên: tách logic ra hàm pure để test không cần mạng/DB.
- Chạy: `cargo test --workspace`. Thêm test cho mỗi bug fix trước khi sửa (RED→GREEN).
- **Property-based test (`proptest`)** cho logic thuần trong `core/` (parser, state machine, serde round-trip): sinh input ngẫu nhiên để bắt edge-case mà example test bỏ sót. Hợp nhất với invariant dạng "encode rồi decode == giá trị gốc".
  ```rust
  proptest! {
      #[test]
      fn roundtrip(x in any::<MyInput>()) {
          prop_assert_eq!(decode(&encode(&x)), x);
      }
  }
  ```
- **Snapshot test (`insta`)** bổ sung cho golden test: `cargo insta review` xem diff output trực quan, dễ duyệt hơn so string tay — hợp output CLI/serde. `insta::assert_snapshot!(output)` / `assert_yaml_snapshot!`; snapshot lưu `tests/snapshots/`, commit cùng code.

### Benchmark — Divan (chỉ khi cần đo hiệu năng)

Template **không kèm benchmark mặc định** (không có Criterion hay harness nào). Cần đo thì dùng **Divan** `0.1.21`: API là một attribute, ít boilerplate, in bảng median/mean theo từng kích thước đầu vào.

```toml
# Cargo.toml của crate cần đo
[dev-dependencies]
divan = "0.1.21"

[[bench]]
name = "parse"       # file benches/parse.rs
harness = false      # bắt buộc — Divan tự có main
```

```rust
// benches/parse.rs
fn main() {
    divan::main();
}

#[divan::bench(args = [10, 100, 1000])]            // chạy lại với từng kích thước đầu vào
fn parse_kv(n: usize) -> usize {
    let input: String = (0..n).map(|i| format!("key{i}: value{i}\n")).collect();
    divan::black_box(my_crate::parse_kv(divan::black_box(&input))).len()
}
```

- Chạy: `cargo bench` (lọc theo tên: `cargo bench -- parse`). Đã chạy thử trong project mẫu (Rust 1.99): ra bảng fastest/median/mean theo 3 kích thước.
- `cargo clippy --workspace --all-targets` vẫn biên dịch cả `benches/` nên CI bắt lỗi build của bench; `cargo nextest` **không** chạy bench.
- Số đo phụ thuộc máy: **không** so giữa máy dev và runner CI, **không** đưa ngưỡng thời gian vào CI gate (flaky). Dùng để so trước/sau trên cùng máy.
- Lưu ý khi chọn: bản `0.1.21` phát hành 04/2025, ít cập nhật gần đây.

### Mutation testing — cargo-mutants (khi cần chứng minh test có bắt lỗi thật)

`cargo-mutants` 27.1.0 sửa code từng chỗ nhỏ (đổi `+` thành `-`, thay hàm bằng giá trị mặc định, xoá `!`…) rồi chạy test. Test vẫn xanh = mutant
**MISSED** = chỗ test yếu. Cấu hình ở `.cargo/mutants.toml` (dùng nextest, test cả workspace).

```sh
cargo install cargo-mutants --locked        # build ~vài phút
cargo mutants --list -f crates/core/src/x.rs   # xem sẽ thử những mutant nào, không chạy
cargo mutants -f crates/core/src/x.rs -j 2     # chạy 1 file; báo cáo ở mutants.out/ (missed.txt = chỗ test yếu)
```

- **Chậm**: mỗi mutant = build + chạy toàn bộ test (template này có 603 mutant; 34 mutant của `progress.rs` mất vài phút ở `-j 2`).
  Vì vậy **không đưa vào CI mỗi push**. Chạy theo file/PR khi sửa logic quan trọng, hoặc khi bên test yêu cầu mutation verify (`risk: high`).
- Cách đọc kết quả: `caught` tốt · `missed` = viết thêm test bắt đúng dòng đó rồi chạy lại · `unviable` = mutant không biên dịch được, bỏ qua · `timeout` = coi như đã bị bắt.
- Đã dùng thật trên `crates/core/src/progress.rs`: lần 1 **8 missed / 34** (giá trị `since` mặc định, `round` dạng chuỗi cũ, giữ `null`) →
  thêm 3 test → lần 2 **0 missed** (33 caught, 1 unviable).
- Không cố đạt 100% ở mọi file: bỏ qua mutant vô nghĩa (log/in ra màn hình) bằng `exclude_re` trong `.cargo/mutants.toml`, và đừng sửa code chỉ để test xanh.

### Dev loop — Bacon (tuỳ chọn, dành cho người code)

`bacon.toml` có sẵn ở root: `bacon` chạy `cargo check/clippy/nextest` **nền**, tự chạy lại mỗi lần lưu file → thấy lỗi ngay lúc code.
Job `clippy` / `nextest` / `doctest` chạy **đúng lệnh CI**, nên xanh ở đây = xanh trên CI.

```sh
cargo install bacon --locked       # hoặc: cargo binstall bacon
bacon                              # TUI, job mặc định = clippy (phím t = nextest, c = check)
bacon nextest -- <tên test>        # chạy 1 test
bacon --headless -j clippy         # không giao diện, in ra stdout (đã chạy thử với bacon 3.26.0)
```

- Agent và CI **không cần** bacon, vẫn gọi thẳng `cargo`. Đây là tiện ích cho người.
- Cargo < 1.100 in cảnh báo `ignoring registry.global-min-publish-age`, bacon đếm thành "1 warning" dù code sạch. Nâng cargo ≥ 1.100 là hết.

## 7. Verify commands (chuẩn, đưa vào project-config)

Chạy trước khi báo xong, theo thứ tự:

```
cargo fmt --all --check          # format
cargo clippy --workspace --all-targets -- -D warnings   # lint, deny warnings
cargo build --workspace --release   # build
cargo test --workspace           # test
```

Khai trong `.context/project-config.md`:
```
package_manager: cargo
source_roots: [src]              # hoặc [crates/core, crates/server, crates/web]
test_command: cargo test --workspace
lint_command: cargo clippy --workspace --all-targets -- -D warnings
typecheck_command: cargo check --workspace
build_command: cargo build --workspace --release
install_command: cargo fetch
```

## 8. Pitfalls hay gặp (ghi lại để khỏi lặp)

- Quên `--workspace` → chỉ build/test crate hiện tại, miss lỗi crate khác.
- `clippy` fail CI vì warning nhỏ → chạy `cargo clippy --fix` local trước khi commit.
- Edit `Cargo.lock` tay → đừng; để cargo quản. Commit `Cargo.lock` cho binary (reproducible), cân nhắc bỏ cho library.
- Block async bằng `std::fs`/`std::thread::sleep` → treo runtime. Dùng bản `tokio::`.
