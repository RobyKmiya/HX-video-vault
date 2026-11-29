import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import type { WallpaperLockConfig, WallpaperSource } from "../types";
import { describeWallpaper, wallpaperPreviewUrl } from "../wallpapers";

/**
 * 显示区域裁剪框：框内按锁屏比例（cover）显示这张图，拖动 = 移动取景位置；
 * 松手保存为 object-position 百分比（0-100），锁屏按它裁切、不再响应拖拽。
 * （画匣 2026-11-27 同款约定：锁屏壁纸不要能拖动，取景在设置里定。）
 */
function CropEditor({
  url,
  crop,
  onCommit,
}: {
  url: string;
  crop: { x: number; y: number } | null;
  onCommit: (next: { x: number; y: number } | null) => void;
}) {
  const frameRef = useRef<HTMLDivElement>(null);
  const imgRef = useRef<HTMLImageElement>(null);
  const dragRef = useRef<{
    px: number;
    py: number;
    cx: number;
    cy: number;
    moved: boolean;
  } | null>(null);
  const [draft, setDraft] = useState(crop ?? { x: 50, y: 50 });

  useEffect(() => {
    setDraft(crop ?? { x: 50, y: 50 });
  }, [url, crop]);

  const clamp = (value: number) => Math.max(0, Math.min(100, value));

  /** cover 缩放下图片超出框的像素量（某一轴没溢出就固定居中）。 */
  function overflow(): { ox: number; oy: number } {
    const frame = frameRef.current;
    const img = imgRef.current;
    if (!frame || !img || !img.naturalWidth || !img.naturalHeight) {
      return { ox: 0, oy: 0 };
    }
    const scale = Math.max(
      frame.clientWidth / img.naturalWidth,
      frame.clientHeight / img.naturalHeight,
    );
    return {
      ox: img.naturalWidth * scale - frame.clientWidth,
      oy: img.naturalHeight * scale - frame.clientHeight,
    };
  }

  return (
    <div className="wallpaper-crop">
      <p className="hint">
        显示区域：在框内拖动这张图（比例即锁屏），松手即保存；锁屏上的壁纸不再响应拖动。
      </p>
      <div
        className="wallpaper-crop-frame"
        ref={frameRef}
        onPointerDown={(event) => {
          event.currentTarget.setPointerCapture(event.pointerId);
          dragRef.current = {
            px: event.clientX,
            py: event.clientY,
            cx: draft.x,
            cy: draft.y,
            moved: false,
          };
        }}
        onPointerMove={(event) => {
          const drag = dragRef.current;
          if (!drag) return;
          const dx = event.clientX - drag.px;
          const dy = event.clientY - drag.py;
          if (Math.abs(dx) + Math.abs(dy) < 2) return;
          drag.moved = true;
          const { ox, oy } = overflow();
          setDraft({
            x: ox > 1 ? clamp(drag.cx - (dx / ox) * 100) : 50,
            y: oy > 1 ? clamp(drag.cy - (dy / oy) * 100) : 50,
          });
        }}
        onPointerUp={() => {
          const drag = dragRef.current;
          dragRef.current = null;
          if (drag && drag.moved) onCommit(draft);
        }}
      >
        <img
          ref={imgRef}
          src={url}
          alt=""
          draggable={false}
          style={{ objectPosition: `${draft.x}% ${draft.y}%` }}
        />
      </div>
      <div style={{ marginTop: 8 }}>
        <button
          type="button"
          className="btn"
          onClick={() => onCommit(null)}
          title="恢复居中显示"
        >
          重置居中
        </button>
      </div>
    </div>
  );
}

/**
 * 设置 → 壁纸锁。配置落在 Rust 的 settings.json（安装目录的「关闭壁纸锁.cmd」才救得了急），
 * 这里只做 UI。列表点某一条才预览，避免多图并发加载卡顿。
 */
export default function WallpaperLockSettings() {
  const [config, setConfig] = useState<WallpaperLockConfig | null>(null);
  const [busy, setBusy] = useState(false);
  const [hint, setHint] = useState("");
  const [password, setPassword] = useState("");
  /** 选中某条壁纸才加载它的预览；selected 是列表下标。 */
  const [selected, setSelected] = useState<number | null>(null);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);

  useEffect(() => {
    void (async () => {
      try {
        setConfig(await api.getWallpaperLock());
      } catch (error) {
        setHint(`读取壁纸锁失败：${String(error)}`);
      }
    })();
  }, []);

  useEffect(() => {
    if (selected === null || !config) {
      setPreviewUrl(null);
      return;
    }
    const wall = config.walls[selected];
    if (!wall) {
      setPreviewUrl(null);
      return;
    }
    setPreviewUrl(wallpaperPreviewUrl(wall));
  }, [selected, config]);

  if (!config) {
    return <p className="hint">正在读取壁纸锁…</p>;
  }

  const persist = async (next: WallpaperLockConfig, done = "已保存") => {
    setBusy(true);
    setHint("");
    try {
      setConfig(await api.saveWallpaperLock(next));
      setHint(done);
    } catch (error) {
      setHint(`保存失败：${String(error)}`);
    } finally {
      setBusy(false);
    }
  };

  const pickLocal = async () => {
    const picked = await open({
      multiple: true,
      filters: [
        { name: "图片", extensions: ["jpg", "jpeg", "png", "webp", "gif", "bmp", "avif"] },
      ],
    });
    if (!picked) return;
    const list = Array.isArray(picked) ? picked : [picked];
    const sources: WallpaperSource[] = list
      .filter((path): path is string => typeof path === "string")
      .map((path) => ({ kind: "file", reference: path }));
    if (sources.length === 0) return;
    void persist(
      { ...config, walls: [...config.walls, ...sources] },
      `已添加 ${sources.length} 张壁纸`,
    );
  };

  const removeWall = (index: number) => {
    setSelected((current) => {
      if (current === null) return null;
      if (current === index) return null;
      return current > index ? current - 1 : current;
    });
    void persist(
      { ...config, walls: config.walls.filter((_, current) => current !== index) },
      "已移除",
    );
  };

  const savePassword = async () => {
    setBusy(true);
    setHint("");
    try {
      setConfig(await api.setWallpaperPassword(password));
      setPassword("");
      setHint(
        password.trim()
          ? "密码已更新（下次启动生效）"
          : "密码已清除：无密码，启动时点一下即进",
      );
    } catch (error) {
      setHint(`设置密码失败：${String(error)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <label>壁纸锁</label>
      <p className="hint">
        开启后，启动影匣先看到自己的壁纸，输密码才进库。定位是防君子不防小人，不做防破解；
        忘了密码就双击安装目录里的「关闭壁纸锁.cmd」。
      </p>

      <div className="field-row">
        <select
          value={config.enabled ? "1" : "0"}
          onChange={(event) =>
            void persist(
              { ...config, enabled: event.target.value === "1" },
              event.target.value === "1" ? "壁纸锁已开启（下次启动生效）" : "壁纸锁已关闭",
            )
          }
        >
          <option value="0">关闭</option>
          <option value="1">开启（启动时先锁屏）</option>
        </select>
        <select
          value={String(config.intervalSecs)}
          onChange={(event) =>
            void persist({ ...config, intervalSecs: Number(event.target.value) }, "已更新轮换间隔")
          }
        >
          <option value="0">不轮换</option>
          <option value="10">10 秒轮换</option>
          <option value="30">30 秒轮换</option>
          <option value="60">1 分钟轮换</option>
          <option value="300">5 分钟轮换</option>
          <option value="1800">30 分钟轮换</option>
        </select>
        <button className="btn" onClick={() => void pickLocal()} disabled={busy}>
          添加图片…
        </button>
      </div>

      <div className="field-row">
        <input
          type="password"
          value={password}
          onChange={(event) => setPassword(event.target.value)}
          placeholder={config.hasPassword ? "有密码；留空保存 = 清除" : "未设密码（点一下就进）"}
          style={{ flex: 1 }}
        />
        <button className="btn" onClick={() => void savePassword()} disabled={busy}>
          保存密码
        </button>
      </div>

      {hint && <p className="hint">{hint}</p>}

      {config.walls.length > 0 && (
        <div className="wallpaper-list">
          {config.walls.map((wall, index) => (
            <div
              className={`wallpaper-row${selected === index ? " is-selected" : ""}`}
              key={`${wall.kind}-${wall.reference}-${index}`}
            >
              <button
                type="button"
                className="wallpaper-row-main"
                onClick={() => setSelected(selected === index ? null : index)}
                title={selected === index ? "收起预览" : "点击预览与取景"}
              >
                <span className="wallpaper-row-index">{index + 1}</span>
                <span className="wallpaper-row-name">{describeWallpaper(wall)}</span>
              </button>
              <button
                type="button"
                className="wallpaper-item-remove"
                title="移除这张"
                onClick={() => removeWall(index)}
              >
                ×
              </button>
            </div>
          ))}
        </div>
      )}
      {selected !== null && config.walls[selected] && previewUrl && (
        <CropEditor
          url={previewUrl}
          crop={config.walls[selected].crop ?? null}
          onCommit={(crop) => {
            const walls = config.walls.map((wall, i) =>
              i === selected ? { ...wall, crop } : wall,
            );
            void persist({ ...config, walls }, "显示区域已保存");
          }}
        />
      )}
    </>
  );
}
