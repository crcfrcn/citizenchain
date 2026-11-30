// 读取后端机构码中文标签并合并并发请求和模块缓存。 / Read the Chinese label of the back-end institution code and merge the concurrent request and module cache.

import { useEffect, useState } from 'react';
import { request } from "../workspace/http";

export type InstitutionCodeLabelMap = Record<string, string>;

type CidLabelsResponse = {
  institutionLabels: { institutionCode: string; institutionCodeLabel: string }[];
};

let cache: InstitutionCodeLabelMap | null = null;
let inflight: Promise<InstitutionCodeLabelMap> | null = null;

function loadInstitutionCodeLabels(): Promise<InstitutionCodeLabelMap> {
  if (cache) return Promise.resolve(cache);
  if (!inflight) {
    inflight = request<CidLabelsResponse>('/api/public/cid/labels', { method: 'GET' })
      .then((data) => {
        const map: InstitutionCodeLabelMap = {};
        for (const item of data.institutionLabels) {
          map[item.institutionCode] = item.institutionCodeLabel;
        }
        cache = map;
        return map;
      })
      .catch((err) => {
        inflight = null; // 失败不缓存,允许下次重试 / Failure will not be cached, and retry is allowed next time.
        throw err;
      });
  }
  return inflight;
}

/**
 * 返回机构码→中文标签映射。数据到达前为空对象,消费方按 `map[code] || code` 兜底显示裸码; / Return the institution-code-to-Chinese-label mapping. Until data arrives, return an empty object; consumers use map[code] || code to display the raw code as a fallback;
 * 拉取完成后模块级缓存,后续组件挂载即同步命中。拉取失败时保持空映射(全兜底裸码),不阻断页面。 / Cache the fetched mapping at module scope so later component mounts hit it synchronously. On fetch failure, retain an empty mapping, fall back to raw codes everywhere, and do not block the page.
 */
export function useInstitutionCodeLabels(): InstitutionCodeLabelMap {
  const [labels, setLabels] = useState<InstitutionCodeLabelMap>(cache ?? {});
  useEffect(() => {
    if (cache) {
      setLabels(cache);
      return;
    }
    let alive = true;
    loadInstitutionCodeLabels()
      .then((map) => {
        if (alive) setLabels(map);
      })
      .catch(() => {
        /* 兜底裸码,已在渲染处处理 / Fall back to the raw code; the rendering code already handles this. */
      });
    return () => {
      alive = false;
    };
  }, []);
  return labels;
}
