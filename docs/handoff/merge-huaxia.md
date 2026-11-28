# 影画匣全量融合调研（M9）

> 2026-11-29 · workbuddy
> 目标：把「影匣」（视频库）全量并入「画匣」（图片/本子库），成为一个应用里的两个库视图。
> 本文件只做技术调研与分期方案，不含代码改动。

## -1. 跨窗口结论对齐（重要）

画匣侧会话已独立得出结论（见 `projects/huaxia/state.json` 1.2.16 note，已回复管理员）：
**推荐「生长」不推荐「全搬」**——抄影匣的交互设计与数据字段，但在画匣骨架上实现：
视频先作为 **archive 的一种 mediaType** 进同一个库/标签/收藏体系，再逐步长出视频专属视图与播放器。

本文件与该结论**方向一致**（宿主 = 画匣），差异只在落地形态：

| 方案 | 描述 | 优点 | 代价 |
|---|---|---|---|
| **A. 生长（画匣侧推荐，采纳为主）** | `archives` 加 `media_type`（image/comic/video），视频字段（时长/宽高/播放进度/封面帧）作为可选列并入同一套库/标签/收藏 | 一套标签/收藏/搜索/下载中心，天然融合；列表/详情复用度高 | `archives` 表要加视频列；阅读器假设「有页数」，播放器要绕开 |
| B. 双库并挂（本文件原方案） | 新 `video_items` 表，标签/收藏通过 scope 打通 | 影匣 schema 原样搬家，迁移脚本简单 | 两套"作品"概念长期并存，搜索/标签要跨表 union，融合度低 |

**修正后的分期**：M9.1 只读共库照旧（读 vault.db 出网格验证数据面）；
M9.2 起按方案 A——`archives.media_type='video'` + 视频可选列，`media.rs/player.rs` 搬进画匣，
影匣的 `downloader/bridge/importer` 作为画匣下载中心与导入流水线的一部分并入；
「编号夹 + import_seq」作为视频的排序元数据保留。

## 0. 结论摘要

- **推荐路径：画匣做宿主，影匣做「视频库」子系统**。同一个进程、同一个 UI 壳、同一套标签/收藏/下载中心，两个库视图（图片/本子 ↔ 视频）各自独立浏览。
- **不建议**把影匣的界面整块 iframe/子窗口塞进画匣：两套路由、两套设置、两套快捷键会长期打架。
- 必须搬进画匣的四块：**播放器（mpv + 内置）、媒体探测（ffprobe/封面/接触表）、下载器（解析/队列/元数据钩子）、本地桥（17890）**。重复实现成本高于搬迁。
- 分 5 期落地，每期都能单独回滚；**写路径只允许一个写者**（画匣），影匣在过渡期降为只读。

## 1. 现状对照

| 维度 | 画匣（huaxia） | 影匣（yingxia） |
|---|---|---|
| 源码 | `D:\Qoderwork` | `D:\VideoVault` |
| 版本 / 体积 | 1.2.15 / exe 26.7 MB | 1.2.14 / exe 9.77 MB |
| 技术栈 | Tauri 2.12 + Rust + WebView2 + React19 + TS | Tauri 2 + Rust + WebView2 + React + TS |
| 库根 | `F:\Hthings\BENZI`（外接盘） | `F:\Hthings\Supervideo`（外接盘） |
| 数据库 | `<库根>\.gallery\library.db` | `<库根>\.vault\vault.db` |
| 主表 | `archives`（rel_path、page_count、rating、cover_key、content_hash） | `videos`（绝对 path、import_seq、folder_no/slot_no、source_*、tag_text） |
| 标签 | `tags` + `tag_categories` + `archive_tags` + `tag_text` | `tags`(category='网页') + `video_tags` + `tag_text` |
| 收藏 | `collections` + `collection_archives` | `collections`(含 system「待看」) + `collection_videos` |
| 队列 | `queues` / `queue_archives`（阅读队列） | `download_tasks` + `web_hooks` |
| 下载 | `netdl.rs`：18comic/exhentai 等 + gallery-dl | `downloader.rs`：hanime1 / rule34video + 通用直链 |
| 阅读/播放 | 阅读器（双页、书签） | mpv / 内置播放器、进度、老板键 |
| 桥 | 无固定端口（图片临时服务随机端口） | `127.0.0.1:17890`（/ping /check /hook /download /meta /window） |
| 导入 | 扫描/压缩包/散图收藏夹 | 拖拽导入 + 编号夹（1..N，每夹 200） |
| 发版 | `scripts/release.mjs --fast`（4~5 分钟） | 手工 `tauri build` + tag → GitHub Actions |
| 测试 | 99 passed / 4 ignored | 68 passed / 2 ignored |

**关键差异**：画匣用 **相对路径 + 库根**，影匣用**绝对路径 + 物理编号夹**。迁移时路径必须先归一，否则会重演影匣历史上「扫描判丢失再插一条」的幽灵行问题。

## 2. 数据模型迁移映射

| 影匣 | 画匣目标 | 说明 |
|---|---|---|
| `videos` | 新表 `video_items` | 字段对齐 `archives` 风格：`rel_path`、`file_size`、`file_mtime`、`duration_ms`、`width/height`、`cover_key`、`added_at`、`last_played_at`、`progress_ms`、`finished`；保留 `import_seq`（导入身份证）与 `folder_no/slot_no` 作为展示排序 |
| `tags` / `video_tags` | `tags` + 新 `video_tags` | 统一到一张 `tags`，加 `scope`（`image`/`video`/`all`）；`tag_text` 继续做搜索冗余列 |
| `collections` | `collections` 加 `kind` | 画匣现有收藏夹是图片语义（`cover_archive_id`），加 `media_kind` 或 `cover_video_id`；影匣的 system「待看」迁成 `is_default` 类似的系统收藏 |
| `web_hooks` | `download_hooks` | 字段不变（url/title/author/site/tags/note/applied_id），`applied_video_id` 改为通用 `applied_item_id` |
| `download_tasks` | `download_tasks`（并入下载中心） | 与画匣 `netdl` 的任务表合并，加 `engine`（curl / gallery-dl）与 `bytes_done/bytes_total/speed` |
| `video_covers` | `cover_key` | 画匣封面是 key 索引的缓存；视频封面/接触表沿用 `.gallery/cache/` 目录规范 |

**迁移顺序**（dry-run 产出报告，不写库）：
1. 路径归一：绝对路径 → 相对库根，统一反斜杠；
2. 视频行映射：`videos` → `video_items`，`import_seq` 冲突按 `added_at, id` 重排；
3. 标签合并：同名标签合并，`category='网页'` → `scope='video'`；
4. 收藏迁移：影匣自定义收藏 → 画匣 `collections`（带 `kind='video'`）；
5. 校验：两边条数、总时长、标签关联数、收藏条目数逐项对账。

## 3. 必须搬迁的模块（影匣 → 画匣）

| 模块 | 依赖 | 备注 |
|---|---|---|
| `media.rs`（ffprobe/抽帧/接触表） | ffmpeg/ffprobe、blake3 | 画匣已有 ffmpeg 依赖与缓存目录规范，接进去即可 |
| `player.rs` / `mpv.rs` | mpv IPC、windows-sys | 需要处理「mpv 是独立顶层窗口」和老板键联动 |
| `downloader.rs` | curl、`netproxy` | 解析器（hanime/rule34）与队列健康度一起搬 |
| `netproxy.rs` | WinINET 注册表 | 画匣 `netdl::proxy_arg()` 已有同款逻辑，合并成一份 |
| `bridge.rs` | std HTTP | 17890 作为统一桥；画匣现有随机端口服务不动 |
| `importer.rs`（拖拽导入） | 文件复制 | 与画匣导入逻辑合并成一套「入库流水线」 |

前端要搬：`VideoCard`、`Player`、详情抽屉的视频字段、`DownloadPanel`、设置里的视频项。

## 4. 分期方案

### M9.1 共库只读（1~2 天）
- 画匣加 feature flag `video_library`（默认关），侧栏出现「视频」入口；
- **只读**打开 `vault.db`（`mode=ro`），渲染视频网格（复用封面懒加载）；
- 不写库、不播放、不下载；验收：1900+ 条能滚动、封面/标签筛选正常。
- 回滚：关 flag，画匣行为完全不变。

### M9.2 播放闭环（2~3 天）
- 移植 `media.rs` / `player.rs` / `mpv.rs`；
- 视频卡片双击播放、进度回写（先写 vault.db，仍由影匣主写）；
- 老板键、「上一条/下一条」、沉浸模式跟画匣窗口生命周期对齐；
- 验收：mpv 与内置两种引擎各播 3 条，进度/完成状态正确。

### M9.3 写路径合并（3~5 天，风险最高）
- 画匣成为**唯一写者**：扫描、整理、导入、下载入库都走画匣；
- 影匣降级为只读（或直接停用），避免双写；
- 迁移脚本正式跑一次，保留 `vault.db.bak-<日期>` 快照；
- 验收：新增 20 条（下载 10 + 拖拽 10）→ 编号夹/slot/import_seq/标签/出处全对；`board check` 数据对账通过。
- 回滚：恢复快照 + 重新装回影匣。

### M9.4 统一体验（3~5 天）
- 标签/收藏/搜索跨两个库统一（一个搜索框，结果分组）；
- 下载中心合一：curl（视频）与 gallery-dl（图片）同一队列、同一健康度面板；
- 油猴脚本桥统一到 17890，脚本兼容图片页与视频页；
- 验收：一次搜索同时命中本子与视频；两类下载在同一面板可见、可暂停/续跑。

### M9.5 退役影匣独立壳（1 天）
- 停发影匣新版本，桌面快捷方式指向画匣；
- 保留 1~2 个旧版本安装包做回滚；
- 文档：HANDOFF 合并成一份，旧的影匣交接单标注「已并入」。

## 5. 风险与坑

1. **外接盘休眠**：画匣一半的坑都来自 `F:` 盘休眠；视频首帧/封面生成更容易触发超时。需要「盘未唤醒时降级为占位图 + 重试」。
2. **双写**：过渡期最危险。规则：**只有画匣写**，影匣只读；两边都不许「顺手修一下」。
3. **路径归一**：影匣历史上有 `F:/x\y` 混写问题；迁移必须先跑 `REPLACE(path,'/','\\')` 再转相对路径。
4. **端口/单实例**：影匣 17890 固定端口、画匣随机端口；统一后要处理端口占用与单实例互踢。
5. **CSP**：影匣为海报放开了 `img-src https:`；画匣 CSP 更严，搬过去要重新评估（建议下载后本地缓存，而不是直连外站图）。
6. **mpv 独立窗口**：老板键隐藏主窗时 mpv 会留在屏幕上（影匣已处理），画匣的窗口管理要接住。
7. **发版节奏**：画匣走 `release.mjs`，影匣走 GitHub Actions；合并后只保留一套，否则版本号会分叉。
8. **用户习惯**：下载面板、油猴脚本、老板键、桌面快捷方式都是肌肉记忆，迁移期要做「同位置同行为」。

## 6. 需要管理员拍板的点

1. **库根**：两个目录同盘不同子目录，是否统一成一个 library root（建议：保留 `BENZI` 与 `Supervideo` 两个子目录，逻辑上同一个根）。
2. **是否保留影匣独立 exe**：建议保留 1~2 个版本做回滚，之后停发。
3. **标签是否合并**：建议合并 + `scope` 区分，搜索默认跨库。
4. **默认播放器**：mpv 还是内置（影匣当前 auto）。
5. **下载中心**：是否接管 gallery-dl（图片）与 curl（视频）两类 worker（建议接管，统一健康度）。

## 7. 下一步可执行项

- [ ] 画匣加 `video_library` flag + 只读打开 `vault.db` 的探针（不改 UI）；
- [ ] 写迁移 dry-run 脚本：输出「videos → video_items」映射报告（条数/冲突/缺失文件）；
- [ ] 选 3 条视频做播放器移植的最小验证（mpv IPC + 进度回写）；
- [ ] 评估 CSP 与封面缓存策略（外站图 vs 本地抽帧）。
