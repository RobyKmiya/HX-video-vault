import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Icon } from "./Icons";
import { api } from "../api";
import { clearDraft, loadDraft, saveDraft } from "../downloadDraft";
import { formatBytes, relativeTime } from "../format";
import type { DownloadTask, ResolveReport, Tag } from "../types";

/** 画质排序：数字越大越好；没标注的排最后 */
function qualityRank(q?: string) {
  switch (q) {
    case "2160p": return 6;
    case "1440p": return 5;
    case "1080p": return 4;
    case "720p": return 3;
    case "480p": return 2;
    case "360p": return 1;
    default: return 0;
  }
}

/** 候选是不是「同一部片的多个画质」：文件名全一样（只是画质不同） */
function isQualityVariants(candidates: { kind: string; name: string }[]) {
  const videos = candidates.filter((c) => c.kind === "video");
  if (videos.length < 2) return false;
  const names = new Set(videos.map((c) => c.name.trim().toLowerCase()));
  return names.size === 1;
}

/**
 * 默认选中：同名多画质时选最高画质；其它情况（不同文件/剧集）选第一个视频候选。
 * 只在「同名多画质」里按画质挑，避免剧集列表里把某一集当成「最高画质」。
 */
function pickBestIndex(candidates: { kind: string; name: string; quality?: string }[]) {
  const variants = isQualityVariants(candidates);
  let best = -1;
  let bestRank = -1;
  candidates.forEach((c, i) => {
    if (c.kind !== "video") return;
    const r = variants ? qualityRank(c.quality) : 0;
    if (best < 0 || r > bestRank) { best = i; bestRank = r; }
  });
  return best;
}

interface Props {
  tags: Tag[];
  /** 设置里的「下载器显示图片预览」，关掉就不加载海报/封面 */
  previews?: boolean;
  /** 并行下载任务数（1~6，设置即时生效） */
  parallel?: number;
  onParallelChange?: (n: number) => void;
  onClose: () => void;
  onImported: () => void;
  notify: (m: string) => void;
}

export function DownloadPanel({ tags, previews = true, parallel = 2, onParallelChange, onClose, onImported, notify }: Props) {
  // 草稿从 localStorage 恢复：切到别的界面/关掉面板再回来，链接、标签、解析结果都还在。
  // 只在首次挂载读一次，别每次渲染都摸 localStorage。
  const [draft] = useState(loadDraft);
  const [url, setUrl] = useState(draft.url);
  const [resolving, setResolving] = useState(false);
  const [report, setReport] = useState<ResolveReport | null>(draft.report);
  const [picked, setPicked] = useState<Set<number>>(() => {
    const best = draft.report ? pickBestIndex(draft.report.candidates) : -1;
    return new Set(best >= 0 ? [best] : []);
  });
  const [tasks, setTasks] = useState<DownloadTask[]>([]);
  const [tagText, setTagText] = useState(draft.tagText);
  const [speeds, setSpeeds] = useState<Record<number, number>>({});
  const lastRefreshAt = useRef(0);

  /** 任务预览：自选封面/接触表直读；已入库的走懒生成中帧（与网格同一套，带缓存）。
   *  没入库的（排队/待标签）还没有视频行，画占位。 */
  const coverCache = useRef(new Map<number, Promise<string>>());
  function TaskCover({ cover, videoId }: { cover: string; videoId: number }) {
    const [src, setSrc] = useState(cover ? convertFileSrc(cover) : "");
    useEffect(() => {
      if (cover) { setSrc(convertFileSrc(cover)); return; }
      if (!videoId) { setSrc(""); return; }
      let alive = true;
      let p = coverCache.current.get(videoId);
      if (!p) {
        p = api.videoCover(videoId).catch(() => "");
        coverCache.current.set(videoId, p);
      }
      void p.then((u) => { if (alive && u) setSrc(u.startsWith("data:") || u.startsWith("http") ? u : convertFileSrc(u)); });
      return () => { alive = false; };
    }, [cover, videoId]);
    return src
      ? <img className="task-cover" src={src} alt="" loading="lazy" />
      : <span className="task-cover placeholder" aria-hidden />;
  }

  useEffect(() => {
    saveDraft({ url, tagText, report });
  }, [url, tagText, report]);

  const refresh = () => api.downloads().then(setTasks).catch((e) => notify(String(e)));
  useEffect(() => {
    refresh();
    void api.startDownloads().catch(() => {});
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void import("@tauri-apps/api/event").then(({ listen }) => {
      return listen("download-progress", (e) => {
        const p = e.payload as {
          id?: number; state?: string; event?: string;
          ingested?: boolean; folderNo?: number; slotNo?: number; error?: string; speed?: number;
        };
        if (p.id && typeof p.speed === "number" && p.state === "running") {
          setSpeeds((prev) => ({ ...prev, [p.id as number]: p.speed as number }));
        }
        if (p.id && (p.state === "done" || p.state === "paused")) {
          setSpeeds((prev) => {
            if (!(p.id as number in prev)) return prev;
            const next = { ...prev };
            delete next[p.id as number];
            return next;
          });
        }
        if (p.state === "done") {
          if (p.ingested && p.folderNo) {
            notify(`已入库：${p.folderNo} 号夹 第 ${p.slotNo} 条（标签 / 原链接 / 作者已挂上）`);
            onImported();
          } else if (p.ingested === false) {
            // 后端入库失败才退回扫库兜底
            notify(p.error ? `入库失败：${p.error}` : "下载完成，正在扫描入库…");
            void api.scan({ root: "", recursive: true }).then(onImported).catch(() => {});
          }
        }
        // 进度事件**不要**逐条全量 refresh（每条都拉全表会把面板刷死，1.4.3 修）：
        // 2 秒合一次；完成/失败等关键态在上面已经即时处理。
        if (!p.state || p.state === "running") {
          if (Date.now() - lastRefreshAt.current > 2000) {
            lastRefreshAt.current = Date.now();
            void refresh();
          }
        }
      });
    }).then((fn) => { if (cancelled) fn(); else unlisten = fn; }).catch(() => {});
    // 联网恢复后自动续跑：监听 online 事件 + 定时检查
    const onOnline = () => { void api.startDownloads().then(refresh).catch(() => {}); };
    window.addEventListener("online", onOnline);
    const timer = window.setInterval(() => {
      void api.downloads().then((list) => {
        if (list.some((t) => t.state === "paused" || t.state === "queued" || t.state === "wait_tag")) onOnline();
      }).catch(() => {});
    }, 30000);
    return () => { cancelled = true; unlisten?.(); window.removeEventListener("online", onOnline); window.clearInterval(timer); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** 输入框里的链接清单：换行/空白分隔，一行一条（1.4.1 批量导入）。 */
  const urlList = () =>
    url.split(/\s+/).map((x) => x.trim()).filter((x) => /^https?:\/\//i.test(x));

  const doResolve = async () => {
    const list = urlList();
    if (list.length === 0) return;
    // 多条链接 = 批量模式：逐条解析 → 勾最高画质 → 直接入队（1.4.1）
    if (list.length > 1) { void batchDownload(list); return; }
    setResolving(true); setReport(null);
    try {
      const r = await api.resolveLink(url.trim());
      setReport(r);
      // 默认只勾最高画质那一个：一页多画质是同一部片，全勾会重复下载
      const best = pickBestIndex(r.candidates);
      setPicked(new Set(best >= 0 ? [best] : []));
      if (!r.note.startsWith("发现")) notify(r.note);
    } catch (e) { notify(String(e)); }
    finally { setResolving(false); }
  };

  /** 批量导入：逐条解析（解析出的作品 tag/作者/备注照常打包），全部入队后统一开跑。 */
  const batchDownload = async (list: string[]) => {
    setResolving(true);
    const extra = tagText.split(/[，,、;；\s]+/).map((x) => x.trim()).filter(Boolean);
    notify(`批量导入：共 ${list.length} 条，逐条解析中…`);
    let ok = 0, dup = 0, failed = 0;
    for (const page of list) {
      try {
        const r = await api.resolveLink(page);
        const best = pickBestIndex(r.candidates);
        const c = best >= 0 ? r.candidates[best] : undefined;
        if (!c) { failed += 1; continue; }
        const packed = [...(r.tags ?? []), ...extra].filter((t, i, arr) => arr.indexOf(t) === i).join(",");
        const res = await api.enqueueDownload({
          url: c.url,
          page_url: page,
          title: r.title || c.name,
          site: r.site || "",
          author: r.author || "",
          tags: packed,
          note: r.note || "",
        });
        if (res.duplicate) { dup += 1; continue; }
        ok += 1;
      } catch {
        failed += 1;
      }
    }
    try { await api.startDownloads(); } catch { /* 队列已在跑也没关系 */ }
    setResolving(false);
    notify(`批量导入完成：新任务 ${ok} 条${dup ? `，重复跳过 ${dup} 条` : ""}${failed ? `，失败 ${failed} 条` : ""}，队列已开跑`);
    setUrl(""); clearDraft();
    await refresh();
  };

  const startDownload = async (candidates = report?.candidates ?? []) => {
    const chosen = candidates.filter((_, i) => picked.has(i));
    if (chosen.length === 0 && report) { notify("至少勾选一个媒体"); return; }
    const list = chosen.length ? chosen : [{ url: url.trim(), name: report?.title || "download", kind: "video" }];
    // 解析出的作品标签 + 手填标签一起打包，去重保序
    const extra = tagText.split(/[，,、;；\s]+/).map((s) => s.trim()).filter(Boolean);
    const packed = [...(report?.tags ?? []), ...extra].filter((t, i, arr) => arr.indexOf(t) === i).join(",");
    try {
      let queued = 0;
      for (const c of list) {
        const r = await api.enqueueDownload({
          url: c.url,
          page_url: url.trim(),
          title: report?.title || c.name,
          site: report?.site || "",
          author: report?.author || "",
          tags: packed,
          note: report?.note || "",
        });
        if (r.duplicate) { notify(r.message); continue; }
        queued += 1;
      }
      await api.startDownloads();
      if (queued > 0) notify(`已加入 ${queued} 个下载任务，完成后自动入库打标`);
      setReport(null); setUrl(""); clearDraft(); await refresh();
    } catch (e) { notify(String(e)); }
  };

  const candidates = report?.candidates ?? [];
  const variants = isQualityVariants(candidates);
  const bestIndex = pickBestIndex(candidates);
  const pickedQuality = report
    ? [...picked].map((i) => report.candidates[i]?.quality || "").find(Boolean) || ""
    : "";

  const runningCount = tasks.filter((t) => t.state === "running").length;
  const pausedCount = tasks.filter((t) => t.state === "paused").length;
  const totalSpeed = Object.values(speeds).reduce((a, b) => a + b, 0);

  const stateLabel: Record<string, string> = {
    queued: "排队中", running: "下载中", paused: "已暂停", done: "已完成", failed: "失败", canceled: "已取消", wait_tag: "待标签",
  };

  return (
    <section className="stats-panel">
      <div className="panel-head">
        <div><h1>下载器</h1><p>贴入网页链接 → 解析媒体 → 下载 → 自动入库打标并收进编号夹；断网保留分片，联网后自动续跑</p></div>
        <button className="icon-btn" onClick={onClose}><Icon name="x" size={18} /></button>
      </div>

      <div className="panel-card">
        <div className="download-input">
          <textarea
            value={url}
            rows={2}
            onChange={(e) => setUrl(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter" && e.ctrlKey) { e.preventDefault(); void doResolve(); } }}
            placeholder={"作品页链接或媒体直链，一次可贴多行批量下载（Ctrl+Enter 解析）\nhttps://example.com/post/123\nhttps://example.com/post/456"}
            style={{ width: "100%", resize: "vertical", minHeight: 52 }}
          />
          <button className="btn primary" onClick={() => void doResolve()} disabled={resolving || !url.trim()}>
            <Icon name="link" size={15} />{resolving ? "解析中…" : urlList().length > 1 ? `批量下载 ${urlList().length} 条` : "解析链接"}
          </button>
        </div>
        <div className="field" style={{ marginTop: 12 }}>
          <label>自动打上的标签（逗号分隔；解析出的作品标签会一并打包）</label>
          <input value={tagText} onChange={(e) => setTagText(e.target.value)} placeholder="例如：B站, 直播录像" />
        </div>
        {tags.length > 0 && (
          <div className="tag-pills" style={{ marginTop: 8 }}>
            {tags.slice(0, 12).map((t) => (
              <button key={t.id} className="pill" onClick={() => setTagText((s) => s ? `${s}, ${t.name}` : t.name)}>+ {t.name}</button>
            ))}
          </div>
        )}
        <p className="hint">解析只读取公开页面 HTML，不上传本机任何数据；遇到需要登录/脚本渲染的站点，请直接贴媒体直链。</p>
      </div>

      {report && (
        <div className="panel-card">
          <div className="resolve-head">
            {previews && report.poster ? (
              <img className="resolve-poster" src={report.poster} alt="" loading="lazy" />
            ) : null}
            <div>
              <h2>{report.title || report.site}</h2>
              <p className="muted">{report.note}</p>
            </div>
            <button className="btn primary" onClick={() => void startDownload()}>
              <Icon name="down" size={15} />下载勾选的 {picked.size} 项{pickedQuality ? `（${pickedQuality}）` : ""}
            </button>
          </div>
          {variants && (
            <p className="hint" style={{ marginTop: 0 }}>
              同一部片的不同画质只能选一个，默认已选最高画质；文件名相同，靠画质标签区分。
            </p>
          )}
          <div className="candidate-list">
            {candidates.map((c, i) => (
              <label key={`${c.url}-${i}`} className={`candidate-row${picked.has(i) ? " picked" : ""}`}>
                <input
                  type={variants ? "radio" : "checkbox"}
                  name={variants ? "vv-quality" : undefined}
                  checked={picked.has(i)}
                  onChange={() => setPicked((prev) => {
                    if (variants) return new Set([i]);
                    const next = new Set(prev);
                    if (next.has(i)) next.delete(i); else next.add(i);
                    return next;
                  })}
                />
                <span className={`candidate-kind ${c.kind}`}>{c.kind === "video" ? "视频" : c.kind === "image" ? "图片" : "压缩包"}</span>
                {c.quality ? <span className="candidate-quality">{c.quality}</span> : null}
                <span className="truncate" title={c.url}>{c.name}</span>
                {i === bestIndex && variants ? (
                  <span className="candidate-best">{c.quality ? "最高画质" : "默认选中"}</span>
                ) : null}
              </label>
            ))}
            {report.candidates.length === 0 && (
              <button className="btn" onClick={() => void startDownload([])}>直接下载这个链接</button>
            )}
          </div>
        </div>
      )}

      <div className="panel-card">
        <div className="resolve-head"><h2>下载队列</h2>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            {runningCount > 0 ? (
              <span className="muted" style={{ fontSize: 12 }}>
                并行 {runningCount} 条 · {formatBytes(totalSpeed)}/s
              </span>
            ) : null}
            <span className="muted" style={{ fontSize: 12 }}>并行数</span>
            <select
              className="select small-select"
              value={parallel}
              title="同时下载的任务数（1~6）"
              onChange={(e) => onParallelChange?.(Number(e.target.value))}
            >
              {[1, 2, 3, 4, 6].map((n) => <option key={n} value={n}>{n}</option>)}
            </select>
            {pausedCount > 0 ? (
              <span className="pause-chip">{pausedCount} 条暂停</span>
            ) : null}
            <button className="btn small" onClick={async () => {
              try { await api.clearDoneDownloads(); await refresh(); } catch (e) { notify(String(e)); }
            }}>清空已完成</button>
            <button className="btn small" onClick={() => {
              const q = tasks.filter((t) => t.state === "queued").length;
              const p2 = tasks.filter((t) => t.state === "paused").length;
              const wt = tasks.filter((t) => t.state === "wait_tag").length;
              notify(`续跑：唤醒队列（排队 ${q} · 暂停 ${p2} · 待标签 ${wt}）——下载/入库进度会以小弹窗跟进`);
              void api.startDownloads().then(refresh);
            }}><Icon name="refresh" size={14} />续跑</button>
          </div>
        </div>
        {tasks.length === 0 ? <p className="muted">还没有下载任务</p> : (
          <div className="task-list">
            {tasks.map((t) => (
              <div className="task-row" key={t.id}>
                {previews && <TaskCover cover={t.cover || ""} videoId={t.video_id || 0} />}
                <span className={`task-state ${t.state}`}>{stateLabel[t.state] || t.state}</span>
                <div className="task-main">
                  <div className="task-title truncate" title={t.url}>{t.title || t.url}</div>
                  <div className="task-bar"><span style={{ width: `${Math.round(t.progress * 100)}%` }} /></div>
                  <div className="task-meta muted">
                    {t.site} · {formatBytes(t.bytes_done)}{t.bytes_total ? ` / ${formatBytes(t.bytes_total)}` : ""}
                    {t.state === "running" && speeds[t.id] ? ` · ${formatBytes(speeds[t.id])}/s` : ""} · {relativeTime(t.created_at)}
                    {t.error ? ` · ${t.error}` : ""}
                  </div>
                </div>
                <button className="icon-btn" title="移除任务" onClick={async () => {
                  try { await api.removeDownload(t.id, false); await refresh(); } catch (e) { notify(String(e)); }
                }}><Icon name="x" size={15} /></button>
              </div>
            ))}
          </div>
        )}
      </div>
    </section>
  );
}
