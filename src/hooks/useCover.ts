/**
 * 取当前曲目的封面（data URL）。
 *
 * 切曲时**先清空**再异步取：否则上一首的封面会残留一帧，
 * 观感上像是"封面慢半拍"。
 */
import { useEffect, useState } from "react";

import { getCover } from "../storage/media";

export function useCover(path: string | null): string | null {
  const [coverUrl, setCoverUrl] = useState<string | null>(null);

  useEffect(() => {
    setCoverUrl(null);
    if (path === null || path === "") {
      return;
    }

    let cancelled = false;
    void getCover(path).then((url) => {
      if (!cancelled) {
        setCoverUrl(url);
      }
    });

    return () => {
      cancelled = true;
    };
  }, [path]);

  return coverUrl;
}
