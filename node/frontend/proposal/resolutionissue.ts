/** 节点既有决议发行详情返回合同；本模块仅声明类型。 / The node has the details of the resolution issuance and returns to the contract; this module only declares the type. */
export type IssuanceAllocationItem = { recipientAccountId: string; amountFen: string };
export type ResolutionIssuanceDetail = { proposalId: string; actorCidNumber: string; proposerRoleCode: string; proposerAccountId: string; reason: string; totalAmountFen: string; allocations: IssuanceAllocationItem[] };
