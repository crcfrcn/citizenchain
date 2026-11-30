// 调用原生接口读取Runtime宪法文档。 / Call the native interface to read the Runtime constitutional document.

import { invoke } from "../client/tauri";
import type { OtherTabsPayload, WhitepaperDocument } from "../control/types";
import type { RuntimeConstitutionDocument } from "./types";

export const guardApi = {

  getRuntimeConstitutionDocument: () =>
    invoke<RuntimeConstitutionDocument>('get_runtime_constitution_document')
};
