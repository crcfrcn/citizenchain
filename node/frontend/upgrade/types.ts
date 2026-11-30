// 定义运行时升级提案公开详情。 / Define the disclosure details of the runtime upgrade proposal.

export type RuntimeUpgradeDetail = {
  proposalId: string;
  proposerAccountId: string;
  reason: string;
  codeHashHex: string;
};