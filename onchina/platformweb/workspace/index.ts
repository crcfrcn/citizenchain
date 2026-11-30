// 宿主SDK唯一公开装配入口；业务产物复用同一React、认证、HTTP和扫码实现。 / The host SDK is the only public assembly entrance; business artifacts reuse the same React, authentication, HTTP and scanning implementation.
import * as react from 'react';
export { react };
export * as react_dom_client from 'react-dom/client';
export * as react_jsx_runtime from 'react/jsx-runtime';
export * as react_jsx_dev_runtime from 'react/jsx-dev-runtime';
export * as antd from 'antd';
export * as ant_design_icons from '@ant-design/icons';
export { default as dayjs } from 'dayjs';
export * as platform_accounts_AccountList from "../accounts/AccountList";
export * as platform_accounts_AccountManageSection from "../accounts/AccountManageSection";
export * as platform_institutions_governance from "../institutions/governance";
export * as platform_authentication_security from "../authentication/security";
export * as platform_authentication_AuthContext from "../authentication/Context";
export * as platform_authentication_passkeyClient from "../authentication/passkeyClient";
export * as platform_authentication_usePasskey from "../authentication/usePasskey";
export * as platform_china_api from "../codes/api";
export * as platform_china_metaCache from "../codes/cache";
export * as platform_core_CitizenSignatureModal from "../qr/CitizenSignatureModal";
export * as platform_core_InstitutionDetailNavLayout from "./DetailLayout";
export * as platform_core_ScanAccountModal from "../qr/ScanAccountModal";
export * as platform_core_cardStyles from "../controls/cardStyles";
export * as platform_core_modalStack from "../controls/modalStack";
export * as platform_core_useChainSign from "../qr/useChainSign";
export * as platform_docs_DocsLibrary from "../documents/Library";
export * as platform_helpers_http from "./http";
export * as platform_helpers_notice from "../controls/notice";
export * as platform_helpers_parseSignedPayload from "../qr/parseSignedPayload";
export * as platform_helpers_cc58 from "../codes/cc58";
export * as platform_hooks_useAuth from "../authentication/useAuth";
export * as platform_hooks_useScope from "../authorization/useScope";
export * as platform_institutions_OwnInstitutionInfoPanel from "../institutions/InfoPanel";
export * as platform_platform_capabilityMap from "./modules";
export * as platform_platform_registryTier from "../authorization/registryTier";
export * as platform_subjects_LegalRepresentativePhoto from "../institutions/Photo";
export * as platform_subjects_api from "../institutions/api";
export * as platform_subjects_institutionLabels from "../institutions/institutionLabels";
export * as platform_subjects_labels from "../institutions/labels";
export * as platform_workspace_WorkspaceShell from "./WorkspaceShell";

export * as platform_institutions_RolesView from "../institutions/RolesView";
export * as platform_institutions_AssignmentsView from "../institutions/AssignmentsView";
export * as platform_institutions_RepresentativeView from "../institutions/RepresentativeView";
export * as platform_institutions_GovernanceReview from "../institutions/GovernanceReview";

// 统一身份CID号展示；只公开UI组件，不改变机构或签名接口。 / Unified identity CID number display; only open UI components, do not change the institution or signature interface.
export * as platform_codes_identityCid from "../codes/identityCid";
export * as platform_controls_IdentityCidInput from "../controls/IdentityCidInput";
