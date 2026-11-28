import type { ResolveReport } from "./types";

/** 下载器草稿：链接、标签、解析结果。切到别的界面/关掉面板再回来不该丢。 */
export interface DownloadDraft {
  url: string;
  tagText: string;
  report: ResolveReport | null;
  at: number;
}

const KEY = "vv.downloadDraft.v1";
const TTL_MS = 30 * 60 * 1000; // 解析出的 CDN 直链带令牌，半小时后基本过期

const EMPTY: DownloadDraft = { url: "", tagText: "", report: null, at: 0 };

export function loadDraft(): DownloadDraft {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return EMPTY;
    const d = JSON.parse(raw) as DownloadDraft;
    if (!d || typeof d.url !== "string") return EMPTY;
    if (Date.now() - (d.at || 0) > TTL_MS) return EMPTY;
    return { url: d.url, tagText: d.tagText || "", report: d.report ?? null, at: d.at || 0 };
  } catch {
    return EMPTY;
  }
}

export function saveDraft(d: Omit<DownloadDraft, "at">) {
  try {
    localStorage.setItem(KEY, JSON.stringify({ ...d, at: Date.now() }));
  } catch {
    /* 隐私模式/配额满就算了，不影响下载 */
  }
}

export function clearDraft() {
  try {
    localStorage.removeItem(KEY);
  } catch {
    /* ignore */
  }
}
