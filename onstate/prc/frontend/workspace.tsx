import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { ReserveGovernance } from '@citizenchain/onstate-platform';

export function PrcWorkspace({ auth }: { auth: AdminAuth }) {
  if (typeof ReserveGovernance !== 'function') {
    return <p role="status">更新节点和链上中国基础宿主后可办理治理业务。</p>;
  }
  return <ReserveGovernance auth={auth} module="prc" />;
}
