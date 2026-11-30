// 机构工作台类型。字段名与后端 workspace DTO 保持 snake_case。 / Type of institutional workbench. The field name and the back-end workspace DTO maintain snake_case.

export type WorkspaceKind =
  | 'registry'
  | 'private'
  | 'judicial'
  | 'legislation'
  | 'public'
  | 'unincorporated';

/** 由后端按准确机构 CID 下发的实例级模块，前端不得按机构码自行推断。 / The instance-level module issued by the back-end according to the accurate institution CID, and the front-end shall not infer by itself according to the institution code. */
export type WorkspaceModule = string;

export type WorkspaceSectionKind = 'operations' | 'display' | 'records';

export type WorkspaceAction = string;

export type WorkspaceActionItem = {
  action: WorkspaceAction;
  title: string;
  enabled: boolean;
};

export type WorkspaceSection = {
  workspace_section: WorkspaceSectionKind;
  workspace_section_title: string;
  workspace_actions: WorkspaceActionItem[];
};

export type InstitutionWorkspace = {
  workspace_kind: WorkspaceKind;
  workspace_title: string;
  workspace_sections: WorkspaceSection[];
  workspace_modules: WorkspaceModule[];
};
