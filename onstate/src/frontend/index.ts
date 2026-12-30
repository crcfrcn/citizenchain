import * as react from 'react';

// 宿主SDK唯一公开装配入口；业务产物复用同一React、认证、HTTP和扫码实现。 / The host SDK is the only public assembly entrance; business artifacts reuse the same React, authentication, HTTP and scanning implementation.

export { react };
export * as react_dom_client from 'react-dom/client';
export * as react_jsx_runtime from 'react/jsx-runtime';
export * as react_jsx_dev_runtime from 'react/jsx-dev-runtime';
export * as antd from 'antd';
export * as ant_design_icons from '@ant-design/icons';
export { default as dayjs } from 'dayjs';
export * as platform_accounts_AccountList from "../../../node/frontend/on/accounts";
export * as platform_accounts_AccountManageSection from "../../../node/frontend/on/accounts";
export * as platform_institutions_governance from "../../../node/frontend/on/orgs";
export * as platform_authentication_security from "../../../node/frontend/on/auth";
export * as platform_authentication_AuthContext from "../../../node/frontend/on/auth";
export * as platform_authentication_passkeyClient from "../../../node/frontend/on/auth";
export * as platform_authentication_usePasskey from "../../../node/frontend/on/auth";
export * as platform_core_CitizenSignatureModal from "../../../node/frontend/on/signing";
export * as platform_core_InstitutionDetailNavLayout from "./workspace";
export * as platform_core_ScanAccountModal from "../../../node/frontend/on/signing";
export * as platform_core_cardStyles from "./cards";
export * as platform_core_modalStack from "../../../node/frontend/on/controls";
export * as platform_core_useChainSign from "../../../node/frontend/on/signing";
export * as platform_helpers_http from "../../../node/frontend/on/http";
export * as platform_helpers_notice from "../../../node/frontend/on/controls";
export * as platform_helpers_parseSignedPayload from "../../../node/frontend/on/signing";
export * as platform_helpers_cc58 from "../../../node/frontend/on/codes";
export * as platform_hooks_useAuth from "../../../node/frontend/on/auth";
export * as platform_institutions_OwnInstitutionInfoPanel from "../../../node/frontend/on/orgs";
export * as platform_platform_capabilityMap from "./modules";
export * as platform_subjects_LegalRepresentativePhoto from "../../../node/frontend/on/orgs";
export * as platform_subjects_api from "../../../node/frontend/on/orgs";
export * as platform_subjects_institutionLabels from "../../../node/frontend/on/orgs";
export * as platform_subjects_labels from "../../../node/frontend/on/orgs";
export * as platform_workspace_WorkspaceShell from "./workspace";

export * as platform_institutions_RolesView from "./workspace";
export * as platform_institutions_onstatePolicy from "./workspace";
export * as platform_institutions_AssignmentsView from "../../../node/frontend/on/orgs";
export * as platform_institutions_RepresentativeView from "../../../node/frontend/on/orgs";
export * as platform_institutions_GovernanceReview from "../../../node/frontend/on/orgs";

// 统一身份CID号展示；只公开UI组件，不改变机构或签名接口。 / Unified identity CID number display; only open UI components, do not change the institution or signature interface.
export * as platform_codes_identityCid from "../../../node/frontend/client/cid";
export * as platform_controls_IdentityCidInput from "../../../node/frontend/on/codes";

// 模块产物只通过宿主公开的组件和函数访问节点工作台。
export * from '../../../node/frontend/on/auth';
export * from '../../../node/frontend/on/http';
export * from '../../../node/frontend/on/controls';
export * from './cards';
export * from '../../../node/frontend/client/cid';
export * from '../../../node/frontend/on/codes';
export * from '../../../node/frontend/on/orgs';
export * from '../../../node/frontend/on/accounts';
export { LocalRolesPanel, RolesView, onstateGovernancePolicy } from './workspace';
export * from '../../../node/frontend/on/signing';

export {
  institutionGovernanceTabs, GovernanceOperationForm, GovernanceTransactionDialog, GovernanceCitizenPay, InstitutionCitizenPay,
  useGovernancePublicRead, type PublicInstitution, type PublicInstitutionDetail, type PublicInstitutionRoster, type PublicProposal, type GovernanceOperation, type GovernanceTransaction,
  governanceAmount, governanceField, governanceWasm, useGovernanceFlow, useGrandpaApprovals, type GovernanceOptions,
} from './workspace';
export type { HistoricalBallotInput } from '../../../node/frontend/on/login';
export type { ProposalListItem, ProposalPageResult } from '../../../node/frontend/proposal/types';
export { formatBalance } from '../../../node/frontend/client/format';

export { RepresentativeInformation, getOwnInstitution } from '../../../node/frontend/on/orgs';
