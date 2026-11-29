import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties, MouseEvent as ReactMouseEvent } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Icon } from "./Icons";
import { api } from "../api";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { bustCover } from "../cover";
import { formatDuration } from "../format";
import { DetailDrawer } from "./DetailDrawer";
import { ContextMenu } from "./ContextMenu";
import type { MenuEntry } from "./ContextMenu";
import { DEFAULT_GESTURES, type GestureAction, type GestureMap } from "../gestures";
import type { Collection, PlaybackInfo, Tag, VideoItem } from "../types";

interface Props {
  info: PlaybackInfo;
  tags: Tag[];
  collections: Collection[];
  onClose: () => void;
  onNext: () => void;
  onPrev: () => void;
  onChanged: () => void;
  onError: (msg: string) => void;
  /** 无边框沉浸模式（去掉系统标题栏，窗口大小不变），由设置/快捷键/双击画面开启 */
  immersive?: boolean;
  onToggleImmersive?: (on: boolean) => void;
  /** 鼠标手势槽位绑定（双击画面 / Ctrl+滚轮） */
  gestures?: GestureMap;
}

const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 3];

/** 画面比例：前四个是「怎么把画面放进窗口」，后面是强制成某个数字比例 */
type AspectKey = "contain" | "cover" | "fill" | "origin" | "16:9" | "4:3" | "1:1" | "21:9" | "9:16";

const ASPECTS: { key: AspectKey; label: string; short: string; hint: string }[] = [
  { key: "contain", label: "全部显示（不裁切）", short: "全部", hint: "整帧可见，多余留黑" },
  { key: "cover", label: "覆盖窗口（裁掉溢出）", short: "覆盖", hint: "铺满窗口，可能裁掉边缘" },
  { key: "fill", label: "填充窗口（会变形）", short: "填充", hint: "强行拉满，比例会失真" },
  { key: "origin", label: "原始尺寸（1:1 像素）", short: "原始", hint: "不放大，超出部分留黑" },
  { key: "16:9", label: "强制 16 : 9", short: "16:9", hint: "宽屏" },
  { key: "4:3", label: "强制 4 : 3", short: "4:3", hint: "老片比例" },
  { key: "1:1", label: "强制 1 : 1", short: "1:1", hint: "方形" },
  { key: "21:9", label: "强制 21 : 9", short: "21:9", hint: "超宽银幕" },
  { key: "9:16", label: "强制 9 : 16", short: "9:16", hint: "竖屏" },
];

const RATIOS: Partial<Record<AspectKey, number>> = {
  "16:9": 16 / 9,
  "4:3": 4 / 3,
  "1:1": 1,
  "21:9": 21 / 9,
  "9:16": 9 / 16,
};

type SideKeyMode = "switch" | "seek";

interface PlayerPrefs {
  autoNext: boolean;
  speed: number;
  aspect: AspectKey;
  autoHide: boolean;
  loopOne: boolean;
  /** 垂直滚轮调音量 */
  wheelVolume: boolean;
  /** 鼠标侧键：切上下条 / 快退快进 */
  sideKey: SideKeyMode;
  /** 播放页默认展开详情 */
  detailOpen: boolean;
}

const PREFS_KEY = "video-vault.player.prefs";

function loadPrefs(): PlayerPrefs {
  const fallback: PlayerPrefs = {
    autoNext: true, speed: 1, aspect: "contain", autoHide: true, loopOne: false,
    wheelVolume: true, sideKey: "switch", detailOpen: false,
  };
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<PlayerPrefs>;
    // 一次性迁移（管理员 2026-11-29）：历史偏好被存成「填充」，竖屏视频整段被裁/变形，
    // 且看着像「比例改不动」。只迁移这一次，之后用户主动选填充/覆盖仍然有效。
    const MIGRATED_KEY = "video-vault.player.aspect-migrated-1";
    let storedAspect: AspectKey = ASPECTS.some((a) => a.key === parsed.aspect)
      ? (parsed.aspect as AspectKey)
      : "contain";
    if (!localStorage.getItem(MIGRATED_KEY)) {
      if (storedAspect === "fill") storedAspect = "contain";
      localStorage.setItem(MIGRATED_KEY, "1");
      localStorage.setItem(PREFS_KEY, JSON.stringify({ ...parsed, aspect: storedAspect }));
    }
    return {
      autoNext: parsed.autoNext ?? fallback.autoNext,
      speed: SPEEDS.includes(parsed.speed ?? 1) ? (parsed.speed as number) : 1,
      aspect: storedAspect,
      autoHide: parsed.autoHide ?? fallback.autoHide,
      loopOne: parsed.loopOne ?? fallback.loopOne,
      wheelVolume: parsed.wheelVolume ?? fallback.wheelVolume,
      sideKey: parsed.sideKey === "seek" ? "seek" : "switch",
      detailOpen: parsed.detailOpen ?? fallback.detailOpen,
    };
  } catch {
    return fallback;
  }
}

export function Player({ info, tags, collections, onClose, onNext, onPrev, onChanged, onError, immersive = false, onToggleImmersive, gestures = DEFAULT_GESTURES }: Props) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const viewportRef = useRef<HTMLDivElement>(null);

  const [prefs, setPrefs] = useState<PlayerPrefs>(loadPrefs);
  const [playing, setPlaying] = useState(false);
  const [current, setCurrent] = useState(0);
  const [duration, setDuration] = useState(info.video.duration_sec);
  const [speed, setSpeed] = useState(prefs.speed);
  const [muted, setMuted] = useState(false);
  const [volume, setVolume] = useState(0.8);
  const [controls, setControls] = useState(true);
  const [menu, setMenu] = useState<"aspect" | "settings" | null>(null);
  /** 播放器里的右键菜单 */
  const [ctx, setCtx] = useState<{ x: number; y: number } | null>(null);
  const [viewport, setViewport] = useState({ w: 0, h: 0 });
  const [detailOpen, setDetailOpen] = useState(prefs.detailOpen);
  const [detailVideo, setDetailVideo] = useState<VideoItem>(info.video);
  const [hud, setHud] = useState<string | null>(null);
  const volRef = useRef(0.8);
  const hudTimer = useRef<number | undefined>(undefined);
  const wheelAcc = useRef(0);
  const hAcc = useRef(0);
  const lastSeekAt = useRef(0);
  const lastSave = useRef(0);
  const hideTimer = useRef<number | undefined>(undefined);
  const resumedFor = useRef<number | null>(null);
  const isMpv = info.source === "mpv";
  const external = info.source === "external" || info.source === "missing";

  const updatePrefs = (patch: Partial<PlayerPrefs>) => {
    setPrefs((prev) => {
      const next = { ...prev, ...patch };
      try { localStorage.setItem(PREFS_KEY, JSON.stringify(next)); } catch { /* 无痕模式忽略 */ }
      return next;
    });
  };

  const aspect = prefs.aspect;
  const aspectLabel = ASPECTS.find((a) => a.key === aspect)?.short ?? "全部";

  const save = useCallback((force = false) => {
    const v = videoRef.current;
    const sec = isMpv ? current : v?.currentTime;
    if (!Number.isFinite(sec)) return;
    const now = Date.now();
    if (!force && now - lastSave.current < 5000) return;
    lastSave.current = now;
    void api
      .watch({ id: info.video.id, progress_sec: sec as number, duration_sec: duration || info.video.duration_sec })
      .catch((e) => onError(String(e)));
  }, [info.video.id, info.video.duration_sec, duration, isMpv, current, onError]);

  // save 的依赖里有时长/进度，会频繁变化；用 ref 让鼠标监听器只挂一次
  const saveRef = useRef(save);
  useEffect(() => { saveRef.current = save; }, [save]);

  // 换片时把上一集的现场清干净，否则进度条会先跳一下再回来
  useEffect(() => {
    setCurrent(0);
    setDuration(info.video.duration_sec);
    setPlaying(false);
    setControls(true);
    setMenu(null);
    resumedFor.current = null;
    setDetailVideo(info.video);
  }, [info.video.id, info.video.duration_sec, info.video]);

  useEffect(() => { volRef.current = volume; }, [volume]);
  useEffect(() => { updatePrefs({ detailOpen }); /* eslint-disable-next-line react-hooks/exhaustive-deps */ }, [detailOpen]);

  // mpv 模式：进度/时长/暂停由 IPC 事件推送，不依赖 <video> 元素
  useEffect(() => {
    if (!isMpv) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void import("@tauri-apps/api/event").then(({ listen }) => {
      return listen("mpv-property", (e) => {
        const p = e.payload as { name: string; data: unknown };
        if (p.name === "time-pos" && typeof p.data === "number") setCurrent(p.data);
        if (p.name === "duration" && typeof p.data === "number") setDuration(p.data);
        if (p.name === "pause") setPlaying(p.data !== true);
      });
    }).then((fn) => { if (cancelled) fn(); else unlisten = fn; }).catch(() => {});
    return () => { cancelled = true; unlisten?.(); };
  }, [isMpv]);

  useEffect(() => {
    if (!isMpv) return;
    const timer = window.setInterval(() => {
      void api.mpvCommand("get_time").catch(() => {});
    }, 5000);
    return () => window.clearInterval(timer);
  }, [isMpv]);

  // 内置播放器：换源后自动起播；有上次进度就跳过去
  useEffect(() => {
    const v = videoRef.current;
    if (!v || isMpv) return;
    if (resumedFor.current === info.video.id) return;
    resumedFor.current = info.video.id;
    v.playbackRate = speed;
    const onMeta = () => {
      if (info.start_sec > 0 && Number.isFinite(v.duration)) {
        v.currentTime = Math.min(info.start_sec, Math.max(0, v.duration - 1));
      }
      void v.play().catch(() => setPlaying(false));
    };
    v.addEventListener("loadedmetadata", onMeta, { once: true });
    void v.play().catch(() => { /* 等 loadedmetadata 再试 */ });
    return () => v.removeEventListener("loadedmetadata", onMeta);
  }, [info.video.id, info.start_sec, info.media_path, isMpv, speed]);

  // 舞台尺寸：比例模式要按可用空间算画面框
  useEffect(() => {
    const el = viewportRef.current;
    if (!el) return;
    const sync = () => setViewport({ w: el.clientWidth, h: el.clientHeight });
    sync();
    const ro = new ResizeObserver(sync);
    ro.observe(el);
    // WebView2 在拖拽缩放/最大化切换时 ResizeObserver 偶发漏发或只给中间态，
    // 测量值停在旧尺寸上，视频就缩在角落不跟窗口走（1.3.2 修）：窗口 resize 再兜底同步。
    window.addEventListener("resize", sync);
    return () => {
      ro.disconnect();
      window.removeEventListener("resize", sync);
    };
  }, []);

  const frameStyle = useMemo<CSSProperties>(() => {
    const W = viewport.w;
    const H = viewport.h;
    const fixed = RATIOS[aspect];
    // contain/cover/fill 交给浏览器原生布局（width/height 100% + object-fit）：
    // 窗口怎么缩都跟着走，不依赖 JS 测量——测量在 WebView2 缩放时会拿到中间态，
    // 之前视频缩在左上角不跟窗口走就是它（1.3.2 修）。JS 像素只留给固定比例与原始尺寸。
    if (!fixed && aspect !== "origin") {
      const fit = aspect === "cover" ? "cover" : aspect === "fill" ? "fill" : "contain";
      return { width: "100%", height: "100%", objectFit: fit };
    }
    if (!W || !H) return { width: "100%", height: "100%", objectFit: "contain" };
    if (fixed) {
      let w = W;
      let h = W / fixed;
      if (h > H) { h = H; w = H * fixed; }
      return { width: w, height: h, objectFit: "fill" };
    }
    // origin：原始尺寸封顶 1:1，窗口再大也不放大
    const vw = info.video.width || 1280;
    const vh = info.video.height || 720;
    const scale = Math.min(1, W / vw, H / vh);
    return { width: vw * scale, height: vh * scale, objectFit: "fill" };
  }, [aspect, viewport.w, viewport.h, info.video.width, info.video.height]);

  const togglePlay = useCallback(() => {
    if (isMpv) { void api.mpvCommand("toggle"); return; }
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) void v.play().catch((e) => onError(String(e))); else v.pause();
  }, [isMpv, onError]);

  const seekBy = useCallback((delta: number) => {
    if (isMpv) { void api.mpvCommand("seek_relative", delta); return; }
    const v = videoRef.current;
    if (!v) return;
    v.currentTime = Math.max(0, Math.min(v.duration || 0, v.currentTime + delta));
  }, [isMpv]);

  const seekTo = useCallback((sec: number) => {
    if (isMpv) { void api.mpvCommand("seek", sec); return; }
    const v = videoRef.current;
    if (!v) return;
    v.currentTime = Math.max(0, Math.min(v.duration || 0, sec));
  }, [isMpv]);

  const changeSpeed = useCallback((next: number) => {
    setSpeed(next);
    if (isMpv) { void api.mpvCommand("speed", next); return; }
    if (videoRef.current) videoRef.current.playbackRate = next;
  }, [isMpv]);

  // 设置页录制的快捷键在 App 里转成这个事件，播放器自己处理播放动作
  useEffect(() => {
    const onAction = (e: Event) => {
      const action = (e as CustomEvent<{ action: string }>).detail?.action;
      if (action === "play.toggle") togglePlay();
      else if (action === "play.speedUp") changeSpeed(SPEEDS[Math.min(SPEEDS.length - 1, SPEEDS.indexOf(speed) + 1)]);
      else if (action === "play.speedDown") changeSpeed(SPEEDS[Math.max(0, SPEEDS.indexOf(speed) - 1)]);
    };
    window.addEventListener("vv-player-action", onAction);
    return () => window.removeEventListener("vv-player-action", onAction);
  }, [togglePlay, changeSpeed, speed]);

  const setMute = useCallback((next: boolean) => {
    setMuted(next);
    if (isMpv) { void api.mpvCommand("volume", next ? 0 : volume * 100); return; }
    if (videoRef.current) videoRef.current.muted = next;
  }, [isMpv, volume]);

  const showHud = useCallback((text: string) => {
    setHud(text);
    window.clearTimeout(hudTimer.current);
    hudTimer.current = window.setTimeout(() => setHud(null), 900);
  }, []);

  const copyPath = useCallback(async () => {
    try {
      await navigator.clipboard.writeText(info.media_path);
      showHud("路径已复制");
    } catch {
      showHud("复制失败");
    }
  }, [info.media_path, showHud]);

  // 滚轮 / 侧键统一入口：音量、进度都在这里算
  const applyVolume = useCallback((delta: number) => {
    const next = Math.max(0, Math.min(1, Math.round((volRef.current + delta) * 100) / 100));
    volRef.current = next;
    setVolume(next);
    setMuted(next === 0);
    if (isMpv) void api.mpvCommand("volume", next * 100);
    else if (videoRef.current) { videoRef.current.volume = next; videoRef.current.muted = next === 0; }
    showHud(next === 0 ? "静音" : `音量 ${Math.round(next * 100)}%`);
  }, [isMpv, showHud]);

  // 右键菜单：把播放器里能做的事收一处（画匣阅读器菜单同款）
  const ctxEntries = useMemo<MenuEntry[]>(() => [
    { label: playing ? "暂停" : "播放", icon: <Icon name={playing ? "pause" : "play"} size={14} />, hint: "空格", onClick: togglePlay },
    { label: "上一条", icon: <Icon name="back" size={14} />, hint: "P", onClick: () => { save(true); onPrev(); } },
    { label: "下一条", icon: <Icon name="forward" size={14} />, hint: "N", onClick: () => { save(true); onNext(); } },
    { label: "后退 10 秒", icon: <Icon name="back" size={14} />, hint: "J", dividerBefore: true, onClick: () => seekBy(-10) },
    { label: "前进 10 秒", icon: <Icon name="forward" size={14} />, hint: "L", onClick: () => seekBy(10) },
    { label: "跳到开头", onClick: () => seekTo(0) },
    { label: "跳到结尾", onClick: () => seekTo(duration) },
    { label: "0.5×", groupTitle: "倍速", dividerBefore: true, checked: speed === 0.5, onClick: () => changeSpeed(0.5) },
    { label: "1×", checked: speed === 1, onClick: () => changeSpeed(1) },
    { label: "1.5×", checked: speed === 1.5, onClick: () => changeSpeed(1.5) },
    { label: "2×", checked: speed === 2, onClick: () => changeSpeed(2) },
    { label: "3×", checked: speed === 3, onClick: () => changeSpeed(3) },
    { label: "全部显示", groupTitle: "画面比例", dividerBefore: true, checked: prefs.aspect === "contain", onClick: () => updatePrefs({ aspect: "contain" }) },
    { label: "铺满窗口", checked: prefs.aspect === "cover", onClick: () => updatePrefs({ aspect: "cover" }) },
    { label: "原始尺寸", checked: prefs.aspect === "origin", onClick: () => updatePrefs({ aspect: "origin" }) },
    { label: muted ? "取消静音" : "静音", icon: <Icon name="volume" size={14} />, hint: "M", dividerBefore: true, onClick: () => setMute(!muted) },
    { label: "复制文件路径", icon: <Icon name="link" size={14} />, onClick: () => void copyPath() },
    { label: "在资源管理器中定位", icon: <Icon name="folder" size={14} />, onClick: () => { void api.revealVideo(info.video.id).catch((e) => onError(String(e))); } },
    { label: "查看详情", icon: <Icon name="info" size={14} />, hint: "I", dividerBefore: true, onClick: () => setDetailOpen(true) },
    { label: "退出播放", icon: <Icon name="x" size={14} />, hint: "Esc", dividerBefore: true, danger: true, onClick: () => { save(true); onClose(); } },
  ], [playing, togglePlay, onPrev, onNext, save, seekBy, seekTo, duration, speed, changeSpeed, prefs.aspect, updatePrefs, muted, setMute, copyPath, info.video.id, onError, setDetailOpen, onClose]);

  // 详情面板里的编辑要即时回显：改完重新取一条，避免用旧的 tags/collections
  const refreshDetail = useCallback(async () => {
    try {
      const fresh = await api.video(info.video.id);
      setDetailVideo(fresh);
    } catch { /* 取不到就继续用旧的 */ }
    onChanged();
  }, [info.video.id, onChanged]);

  // 鼠标：垂直滚轮音量、横向滚轮/Shift+滚轮 进度、侧键按设置切条或快进快退
  // 手势槽位 → 具体动作（画匣同款：手势复用已有的动作实现，不另造一套）
  const runGesture = useCallback((action: GestureAction) => {
    switch (action) {
      case "toggleImmersive": onToggleImmersive?.(!immersive); break;
      case "toggleFullscreen": void wrapRef.current?.requestFullscreen?.(); break;
      case "togglePlay": togglePlay(); break;
      case "volumeUp": applyVolume(0.1); break;
      case "volumeDown": applyVolume(-0.1); break;
      case "seekForward": seekBy(10); break;
      case "seekBackward": seekBy(-10); break;
      case "none": break;
    }
  }, [immersive, onToggleImmersive, togglePlay, applyVolume, seekBy]);

  useEffect(() => {
    const el = stageRef.current;
    if (!el) return;

    const onWheel = (e: WheelEvent) => {
      // Ctrl+滚轮走手势表（画匣同款槽位）；普通滚轮按老规矩：横滚=跳转、竖滚=音量
      if (e.ctrlKey) {
        const action = e.deltaY < 0 ? gestures.ctrlWheelUp : gestures.ctrlWheelDown;
        if (action === "none") return;
        e.preventDefault();
        runGesture(action);
        return;
      }
      const horiz = Math.abs(e.deltaX) > Math.abs(e.deltaY) * 0.6;
      if (horiz) {
        e.preventDefault();
        // 触控板的横滚是一串小 delta，累计够了才走一步，否则会疯跳
        hAcc.current += e.deltaX;
        if (Math.abs(hAcc.current) < 40) return;
        const step = hAcc.current > 0 ? 5 : -5;
        hAcc.current = 0;
        seekBy(step);
        showHud(step > 0 ? "快进 5 秒" : "快退 5 秒");
        return;
      }
      if (e.shiftKey) {
        e.preventDefault();
        const now = Date.now();
        if (now - lastSeekAt.current < 240) return; // 一次滑动只算一步
        lastSeekAt.current = now;
        const step = e.deltaY > 0 ? 10 : -10;
        seekBy(step);
        showHud(step > 0 ? "快进 10 秒" : "快退 10 秒");
        return;
      }
      if (!prefs.wheelVolume) return;
      e.preventDefault();
      // 触控板一次会给很多小 delta，累计到阈值再动一格，避免音量乱跳
      wheelAcc.current += e.deltaY;
      if (Math.abs(wheelAcc.current) < 40) return;
      applyVolume(wheelAcc.current < 0 ? 0.05 : -0.05);
      wheelAcc.current = 0;
    };

    const onMouseDown = (e: MouseEvent) => {
      if (e.button !== 3 && e.button !== 4) return;
      e.preventDefault();
      const forward = e.button === 4;
      if (prefs.sideKey === "seek") {
        seekBy(forward ? 10 : -10);
        showHud(forward ? "快进 10 秒" : "快退 10 秒");
      } else {
        saveRef.current(true);
        // 返回 = 退出播放回到列表（浏览器返回语义），前进 = 下一条
        if (forward) onNext(); else onClose();
      }
    };
    const swallow = (e: MouseEvent) => { if (e.button === 3 || e.button === 4) e.preventDefault(); };

    el.addEventListener("wheel", onWheel, { passive: false });
    el.addEventListener("mousedown", onMouseDown);
    el.addEventListener("mouseup", swallow);
    el.addEventListener("auxclick", swallow);
    return () => {
      el.removeEventListener("wheel", onWheel);
      el.removeEventListener("mousedown", onMouseDown);
      el.removeEventListener("mouseup", swallow);
      el.removeEventListener("auxclick", swallow);
    };
  }, [applyVolume, onNext, onPrev, prefs.sideKey, prefs.wheelVolume, seekBy, showHud, gestures, runGesture]);

  // 快捷键：←→ 5 秒，J/L 10 秒，↑↓ 音量，空格/K 暂停，N/P 上下一条，M 静音，F 沉浸（无边框）
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT")) return;
      const key = e.key.toLowerCase();
      if (e.key === "Escape") {
        save(true);
        if (menu) { setMenu(null); return; }
        // 详情面板开着时，Esc 先收面板，再按一次才退出播放
        if (detailOpen) { setDetailOpen(false); return; }
        if (immersive && onToggleImmersive) { onToggleImmersive(false); return; }
        onClose();
        return;
      }
      if (key === "n") { e.preventDefault(); save(true); onNext(); return; }
      if (key === "p") { e.preventDefault(); save(true); onPrev(); return; }
      if (key === " " || key === "k") { e.preventDefault(); togglePlay(); return; }
      if (e.key === "ArrowRight") { e.preventDefault(); seekBy(5); return; }
      if (e.key === "ArrowLeft") { e.preventDefault(); seekBy(-5); return; }
      if (key === "l") { e.preventDefault(); seekBy(10); return; }
      if (key === "j") { e.preventDefault(); seekBy(-10); return; }
      if (e.key === "ArrowUp") { e.preventDefault(); setMute(false); const v = Math.min(1, volume + 0.1); setVolume(v); if (isMpv) void api.mpvCommand("volume", v * 100); else if (videoRef.current) videoRef.current.volume = v; return; }
      if (e.key === "ArrowDown") { e.preventDefault(); const v = Math.max(0, volume - 0.1); setVolume(v); setMuted(v === 0); if (isMpv) void api.mpvCommand("volume", v * 100); else if (videoRef.current) { videoRef.current.volume = v; videoRef.current.muted = v === 0; } return; }
      if (key === "f") { e.preventDefault(); onToggleImmersive?.(!immersive); return; }
      if (key === "i") { setDetailOpen((v) => !v); return; }
      if (key === "m") { setMute(!muted); return; }
      if (key === "c") { setControls((c) => !c); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, onNext, onPrev, save, menu, togglePlay, seekBy, setMute, volume, muted, isMpv, detailOpen, immersive, onToggleImmersive]);

  useEffect(() => () => save(true), [save]);

  const poke = () => {
    setControls(true);
    window.clearTimeout(hideTimer.current);
    if (!prefs.autoHide) return;
    hideTimer.current = window.setTimeout(() => {
      if (playing) setControls(false);
    }, 2600);
  };

  const seek = (e: ReactMouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const sec = ((e.clientX - rect.left) / rect.width) * duration;
    if (isMpv) { void api.mpvCommand("seek", sec); return; }
    const v = videoRef.current;
    if (!v || !Number.isFinite(v.duration)) return;
    v.currentTime = sec;
  };

  const snapshot = () => {
    if (isMpv) {
      const name = `${info.video.file_name.replace(/[\\/:*?"<>|]/g, "_")}-${Math.floor(current)}s.png`;
      void api.mpvCommand("screenshot", name).catch((e) => onError(String(e)));
      return;
    }
    const v = videoRef.current;
    if (!v) return;
    const canvas = document.createElement("canvas");
    canvas.width = v.videoWidth;
    canvas.height = v.videoHeight;
    canvas.getContext("2d")?.drawImage(v, 0, 0);
    const a = document.createElement("a");
    a.href = canvas.toDataURL("image/png");
    a.download = `${info.video.file_name.replace(/[\\/:*?"<>|]/g, "_")}-${Math.floor(v.currentTime)}s.png`;
    a.click();
  };

  // 把当前画面设为封面：builtin 只把当前秒数交给后端 ffmpeg 精确抽帧
  // （canvas 在 asset 协议下被污染，toDataURL 抛 SecurityError，不能用）；
  // mpv 让 mpv 自己 screenshot-to-file（同样精确），写完轮询登记。
  // external（VLC/缺失）模式下控制条整条隐藏，天然没有这个入口。
  const setCover = async () => {
    try {
      if (isMpv) {
        const path = await api.mpvCoverPath(info.video.id);
        await api.mpvCommand("screenshot", path);
        // IPC 是发完即忘，mpv 写文件有延迟；登记失败就轮询等它落地
        for (let i = 0; ; i++) {
          try { await api.setCoverFromMpv(info.video.id, path); break; }
          catch (e) {
            if (i >= 30) throw e;
            await new Promise((r) => setTimeout(r, 100));
          }
        }
      } else {
        const v = videoRef.current;
        if (!v || !Number.isFinite(v.currentTime)) { showHud("画面还没就绪"); return; }
        await api.setCoverFromTime(info.video.id, v.currentTime);
      }
      bustCover(info.video.id);
      showHud("已设为封面");
      void refreshDetail();
    } catch (e) {
      onError(`设封面失败：${String(e)}`);
    }
  };

  const onEnded = () => {
    void api.watch({ id: info.video.id, progress_sec: duration, duration_sec: duration, completed: true });
    if (prefs.loopOne) {
      const v = videoRef.current;
      if (v) { v.currentTime = 0; void v.play(); }
      return;
    }
    if (prefs.autoNext) { onNext(); return; }
    setPlaying(false);
    setControls(true);
  };

  const controlsVisible = !external && (isMpv || controls);

  return (
    <div
      className={`player-overlay ${immersive ? "is-immersive" : ""}`}
      ref={wrapRef}
      onMouseMove={poke}
      onContextMenu={(e) => {
        // 详情面板内部的右键不弹播放器菜单（那儿有自己的语境）
        if ((e.target as HTMLElement).closest(".player-detail")) return;
        e.preventDefault();
        setCtx({ x: e.clientX, y: e.clientY });
      }}
    >
      {immersive && (
        <>
          {/* 无边框之后没有系统标题栏了，顶部留一条拖动热区：拖动挪窗口，双击=最大化/还原。
              不用 data-tauri-drag-region 属性注入（实测会失效），直接 JS 调 startDragging：
              单击拖动、双击切最大化，与系统标题栏手感一致（1.3.0 修「沉浸时顶部拖不动」）。 */}
          <div
            className="player-drag-strip"
            title="拖动窗口 · 双击最大化/还原"
            onMouseDown={(e) => {
              if (e.button !== 0 || e.detail !== 1) return;
              void getCurrentWindow().startDragging().catch(() => {});
            }}
            onDoubleClick={(e) => {
              e.stopPropagation();
              const win = getCurrentWindow();
              void win.isMaximized().then((max) =>
                max ? win.unmaximize() : win.maximize(),
              ).catch(() => {});
            }}
          />
          {/* 角落还原点：几乎看不见的小圆点，鼠标碰到才明显 —— 沉浸时唯一的退出入口之一。 */}
          <button
            type="button"
            className="player-corner-toggle"
            onClick={(e) => { e.stopPropagation(); onToggleImmersive?.(false); }}
            title="退出沉浸模式 (Esc)"
            aria-label="退出沉浸模式"
          ><span /></button>
        </>
      )}
      <div className="player-main" ref={stageRef}>
      <div className="player-stage" onClick={() => { setMenu(null); poke(); }}>
        {isMpv ? (
          <div className="player-external">
            <Icon name="play" size={38} />
            <h2>mpv 播放器已接管</h2>
            <p>视频在 mpv 窗口中播放。下方控制条会同步进度、倍速与音量，进度自动写回影匣。</p>
            <span className="muted">按 Esc 返回 · 空格暂停/继续 · ←→ 快退快进 · N/P 上下一条</span>
            <span className="muted">画面比例请在 mpv 窗口里按 <b>W</b> / <b>E</b> 循环切换</span>
          </div>
        ) : external ? (
          <div className="player-external">
            <Icon name="info" size={38} />
            <h2>这个格式需要外部播放器</h2>
            <p>{info.player_hint || `${info.video.container.toUpperCase()} 暂不能由内置播放器解码，影匣已记住播放位置。`}</p>
            <button className="btn primary" onClick={async () => {
              try { await api.playExternal(info.video.id); }
              catch (e) { onError(String(e)); }
            }}><Icon name="external" size={16} /> 用 VLC / mpv 从上次位置播放</button>
          </div>
        ) : (
          <div className="player-viewport" ref={viewportRef}>
            <video
              ref={videoRef}
              src={convertFileSrc(info.media_path)}
              style={frameStyle}
              playsInline
              onTimeUpdate={(e) => setCurrent(e.currentTarget.currentTime)}
              onLoadedMetadata={(e) => {
                setDuration(e.currentTarget.duration || 0);
                e.currentTarget.playbackRate = speed;
              }}
              onPlay={() => { setPlaying(true); poke(); }}
              onPause={() => { setPlaying(false); setControls(true); save(true); }}
              onEnded={onEnded}
              onError={(e) => onError(`播放失败：${e.currentTarget.error?.message || "未知错误"}`)}
              onClick={(e) => { e.stopPropagation(); togglePlay(); }}
              onDoubleClick={(e) => { e.stopPropagation(); runGesture(gestures.doubleClick); }}
            />
          </div>
        )}
      </div>

      <div className="player-top">
        <button className="player-round" onClick={() => { save(true); onClose(); }} title="返回 (Esc)">
          <Icon name="left" size={20} />
        </button>
        <div className="player-heading">
          <div className="truncate">{info.video.file_name}</div>
          <div className="player-sub">
            {info.source === "extracted" ? "压缩包内直接播放（已解出单个文件）" : "本地文件"}
            {info.video.watch_count > 0 ? ` · 第 ${info.video.watch_count + 1} 次观看` : ""}
            {!isMpv && !external ? ` · ${info.video.width || "?"}×${info.video.height || "?"} · ${aspectLabel}` : ""}
          </div>
        </div>
        <div className="player-top-right">
          <button
            className={`player-round ${detailOpen ? "on" : ""}`}
            onClick={() => setDetailOpen((v) => !v)}
            title="详情面板 (I)：边看边改标签/评分/备注"
          >
            <Icon name="info" size={18} />
          </button>
          {onToggleImmersive && (
            <button
              className={`player-round ${immersive ? "on" : ""}`}
              onClick={() => onToggleImmersive(!immersive)}
              title={immersive ? "退出沉浸模式（Esc）" : "进入无边框沉浸模式"}
            >
              <Icon name={immersive ? "x" : "fullscreen"} size={18} />
            </button>
          )}
        </div>
      </div>

      {controlsVisible && (
        <div className={`player-controls ${controls || isMpv ? "" : "hidden"}`}>
          <div className="seek" onClick={seek}>
            <span className="seek-fill" style={{ width: `${duration ? (current / duration) * 100 : 0}%` }} />
            <span className="seek-knob" style={{ left: `${duration ? (current / duration) * 100 : 0}%` }} />
          </div>
          <div className="control-row">
            <button className="player-round" onClick={() => { save(true); onPrev(); }} title="上一条 (P)"><Icon name="back" size={18} /></button>
            <button className="player-round primary" onClick={togglePlay} title="播放/暂停 (空格)">
              <Icon name={playing ? "pause" : "play"} size={20} />
            </button>
            <button className="player-round" onClick={() => { save(true); onNext(); }} title="下一条 (N)"><Icon name="forward" size={18} /></button>
            <span className="time-label">{formatDuration(current)} <span>/</span> {formatDuration(duration)}</span>
            <div className="control-spacer" />

            <div className="player-pop-anchor">
              <button
                className={`player-round ${menu === "aspect" ? "on" : ""}`}
                onClick={(e) => { e.stopPropagation(); setMenu(menu === "aspect" ? null : "aspect"); }}
                disabled={isMpv || external}
                title={isMpv ? "mpv 模式请在播放器窗口里调比例" : "画面比例"}
              >
                {aspectLabel}
              </button>
              {menu === "aspect" && (
                <div className="player-pop" onClick={(e) => e.stopPropagation()}>
                  <div className="player-pop-title">画面比例</div>
                  {ASPECTS.map((a) => (
                    <button
                      key={a.key}
                      className={`player-pop-item ${aspect === a.key ? "on" : ""}`}
                      onClick={() => { updatePrefs({ aspect: a.key }); setMenu(null); }}
                      title={a.hint}
                    >
                      <span>{a.label}</span>
                      <span className="muted">{a.short}</span>
                    </button>
                  ))}
                </div>
              )}
            </div>

            <button className="player-round" onClick={() => changeSpeed(SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length])} title="倍速">{speed}×</button>
            <button className="player-round" onClick={() => setMute(!muted)} title="静音 (M)"><Icon name="volume" size={18} style={{ opacity: muted ? 0.4 : 1 }} /></button>
            <input
              className="volume-range" type="range" min="0" max="1" step="0.05"
              value={muted ? 0 : volume}
              onChange={(e) => {
                const val = Number(e.target.value);
                setVolume(val);
                setMuted(val === 0);
                if (isMpv) { void api.mpvCommand("volume", val * 100); return; }
                if (videoRef.current) { videoRef.current.volume = val; videoRef.current.muted = val === 0; }
              }}
            />
            <button className="player-round" onClick={snapshot} title="截图"><Icon name="camera" size={18} /></button>
            <button className="player-round" onClick={() => void setCover()} title="把当前画面设为封面（暂停在喜欢的帧再按）"><Icon name="image" size={18} /></button>

            <div className="player-pop-anchor">
              <button
                className={`player-round ${menu === "settings" ? "on" : ""}`}
                onClick={(e) => { e.stopPropagation(); setMenu(menu === "settings" ? null : "settings"); }}
                title="播放设置"
              >
                <Icon name="settings" size={17} />
              </button>
              {menu === "settings" && (
                <div className="player-pop player-pop-settings" onClick={(e) => e.stopPropagation()}>
                  <div className="player-pop-title">播放设置</div>
                  <label className="player-pop-row">
                    <input type="checkbox" checked={prefs.autoNext} onChange={(e) => updatePrefs({ autoNext: e.target.checked })} />
                    <span>播完自动下一条</span>
                  </label>
                  <label className="player-pop-row">
                    <input type="checkbox" checked={prefs.loopOne} onChange={(e) => updatePrefs({ loopOne: e.target.checked })} />
                    <span>单条循环（压过自动连播）</span>
                  </label>
                  <label className="player-pop-row">
                    <input type="checkbox" checked={prefs.autoHide} onChange={(e) => { updatePrefs({ autoHide: e.target.checked }); if (!e.target.checked) setControls(true); }} />
                    <span>播放时自动隐藏控制条</span>
                  </label>
                  <div className="player-pop-row">
                    <span>默认倍速</span>
                    <select value={prefs.speed} onChange={(e) => { const v = Number(e.target.value); updatePrefs({ speed: v }); changeSpeed(v); }}>
                      {SPEEDS.map((s) => <option key={s} value={s}>{s}×</option>)}
                    </select>
                  </div>
                  <div className="player-pop-row">
                    <span>默认比例</span>
                    <select value={prefs.aspect} onChange={(e) => updatePrefs({ aspect: e.target.value as AspectKey })}>
                      {ASPECTS.map((a) => <option key={a.key} value={a.key}>{a.label}</option>)}
                    </select>
                  </div>
                  <label className="player-pop-row">
                    <input type="checkbox" checked={prefs.wheelVolume} onChange={(e) => updatePrefs({ wheelVolume: e.target.checked })} />
                    <span>滚轮调音量（横滚 / Shift+滚轮调进度）</span>
                  </label>
                  <div className="player-pop-row">
                    <span>鼠标侧键</span>
                    <select value={prefs.sideKey} onChange={(e) => updatePrefs({ sideKey: e.target.value as SideKeyMode })}>
                      <option value="switch">返回列表 / 下一条</option>
                      <option value="seek">快退 / 快进 10 秒</option>
                    </select>
                  </div>
                  <label className="player-pop-row">
                    <input type="checkbox" checked={detailOpen} onChange={(e) => setDetailOpen(e.target.checked)} />
                    <span>播放页默认展开详情（I 键切换）</span>
                  </label>
                  <p className="player-pop-hint">设置存在本机，下次打开影匣仍然生效。详情面板里能直接改评分、标签、目录和备注。</p>
                </div>
              )}
            </div>

            <button className="player-round" onClick={() => void wrapRef.current?.requestFullscreen?.()} title="全屏（浏览器级，Esc 退出）">
              <Icon name="fullscreen" size={18} />
            </button>
          </div>
        </div>
      )}
        {hud && <div className="player-hud">{hud}</div>}
      </div>

      {detailOpen && (
        <div className="player-detail">
          <DetailDrawer
            embedded
            video={detailVideo}
            tags={tags}
            collections={collections}
            onClose={() => setDetailOpen(false)}
            onPlay={() => togglePlay()}
            onChanged={() => void refreshDetail()}
            onError={onError}
          />
        </div>
      )}

      {ctx && (
        <ContextMenu
          x={ctx.x}
          y={ctx.y}
          entries={ctxEntries}
          header={info.video.file_name}
          onClose={() => setCtx(null)}
        />
      )}
    </div>
  );
}
