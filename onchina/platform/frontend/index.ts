import * as react from 'react';

// 宿主SDK唯一公开装配入口；业务产物复用同一React、认证、HTTP和扫码实现。 / The host SDK is the only public assembly entrance; business artifacts reuse the same React, authentication, HTTP and scanning implementation.

export { react };
export * as react_dom_client from 'react-dom/client';
export * as react_jsx_runtime from 'react/jsx-runtime';
export * as react_jsx_dev_runtime from 'react/jsx-dev-runtime';
export * as antd from 'antd';
export * as ant_design_icons from '@ant-design/icons';
export { default as dayjs } from 'dayjs';
export * as platform_accounts_AccountList from "./accounts";
export * as platform_accounts_AccountManageSection from "./accounts";
export * as platform_institutions_governance from "./orgs";
export * as platform_authentication_security from "./auth";
export * as platform_authentication_AuthContext from "./auth";
export * as platform_authentication_passkeyClient from "./auth";
export * as platform_authentication_usePasskey from "./auth";
export * as platform_china_api from "./codes";
export * as platform_china_metaCache from "./codes";
export * as platform_core_CitizenSignatureModal from "./qr";
export * as platform_core_InstitutionDetailNavLayout from "./workspace";
export * as platform_core_ScanAccountModal from "./qr";
export * as platform_core_cardStyles from "./controls";
export * as platform_core_modalStack from "./controls";
export * as platform_core_useChainSign from "./qr";
export * as platform_docs_DocsLibrary from "./docs";
export * as platform_helpers_http from "./http";
export * as platform_helpers_notice from "./controls";
export * as platform_helpers_parseSignedPayload from "./qr";
export * as platform_helpers_cc58 from "./codes";
export * as platform_hooks_useAuth from "./auth";
export * as platform_hooks_useScope from "./access";
export * as platform_institutions_OwnInstitutionInfoPanel from "./orgs";
export * as platform_platform_capabilityMap from "./modules";
export * as platform_platform_registryTier from "./access";
export * as platform_subjects_LegalRepresentativePhoto from "./orgs";
export * as platform_subjects_api from "./orgs";
export * as platform_subjects_institutionLabels from "./orgs";
export * as platform_subjects_labels from "./orgs";
export * as platform_workspace_WorkspaceShell from "./workspace";

export * as platform_institutions_RolesView from "./orgs";
export * as platform_institutions_AssignmentsView from "./orgs";
export * as platform_institutions_RepresentativeView from "./orgs";
export * as platform_institutions_GovernanceReview from "./orgs";

// 统一身份CID号展示；只公开UI组件，不改变机构或签名接口。 / Unified identity CID number display; only open UI components, do not change the institution or signature interface.
export * as platform_codes_identityCid from "./codes";
export * as platform_controls_IdentityCidInput from "./codes";
