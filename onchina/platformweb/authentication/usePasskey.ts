// 读取当前管理员Passkey状态并协调本人注册或更新。 / Read the current administrator's Password status and coordinate your registration or update.

import { useCallback, useState } from "react";
import { useAuth } from "./useAuth";
import { notice } from "../controls/notice";
import { registerPasskey } from "./passkeyClient";

interface UsePasskeyRegistration {
  /** 是否已注册 passkey;null=未知(加载中或出错)。 / Whether it has been registered passkey;null=unknown (loading or error). */
  registered: boolean | null;
  busy: boolean;
  register: () => Promise<void>;
  refresh: () => Promise<void>;
}

export function usePasskeyRegistration(): UsePasskeyRegistration {
  const { auth, passkeyState, refreshPasskey } = useAuth();
  const registered = passkeyState.status === 'ready' ? passkeyState.registered : null;
  const [busy, setBusy] = useState(false);

  const register = useCallback(async () => {
    if (!auth) return;
    setBusy(true);
    try {
      await registerPasskey(auth);
      // 工作台菜单和密钥按钮消费同一份状态，设置成功后同步刷新。 / The workbench menu and the key button consume the same state, and refresh synchronously after the setting is successful.
      await refreshPasskey();
      notice.success("passkey 密钥已设置");
    } catch (error) {
      notice.error(error, "passkey 设置失败");
    } finally {
      setBusy(false);
    }
  }, [auth, refreshPasskey]);

  return { registered, busy, register, refresh: refreshPasskey };
}
