/**
 * 壁纸来源 → 图片 URL（影匣版：只支持本地文件 file 来源）。
 *
 * 展示优先走本地缓存（外接硬盘睡不睡都不影响锁屏/启动屏），没缓存退回 asset:// 原地址。
 */
import { api, assetFileUrl } from "./api";
import type { WallpaperSource } from "./types";

/** 壁纸展示地址：结果顺序与入参对齐，不合法的项是空串。 */
export async function wallpaperDisplayUrls(walls: WallpaperSource[]): Promise<string[]> {
  try {
    const paths = await api.wallpaperCacheUrls(walls);
    return walls.map((wall, index) => {
      const cached = paths[index];
      if (cached) return assetFileUrl(cached);
      return wallpaperUrl(wall) ?? "";
    });
  } catch {
    return walls.map((wall) => wallpaperUrl(wall) ?? "");
  }
}

/** 把一条来源转成可用的图片 URL；不合法返回 null。 */
export function wallpaperUrl(source: WallpaperSource): string | null {
  if (!source?.reference || source.kind !== "file") return null;
  return assetFileUrl(source.reference);
}

/** 预览用原图地址（本地文件直接读）。 */
export function wallpaperPreviewUrl(source: WallpaperSource): string | null {
  return wallpaperUrl(source);
}

/** 设置页里给壁纸起个可读名字。 */
export function describeWallpaper(source: WallpaperSource): string {
  if (source.kind === "file") {
    return source.reference.split(/[\\/]/).pop() || source.reference;
  }
  return source.reference;
}
