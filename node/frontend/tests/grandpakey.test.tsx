// 验证GRANDPA状态、准备和提交IPC及失败不自动重放。 / Verify the status of GRANDPA, prepare and submit IPC, and failure will not be automatically replayed.

import {beforeEach, expect, it, vi} from 'vitest';
import {grandpaKeyChangeApi} from '../grandpa/api';
const mocks=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('../client/tauri',()=>({invoke:mocks.invoke}));
const api=grandpaKeyChangeApi as unknown as Record<string,(...args:unknown[])=>Promise<unknown>>;
beforeEach(()=>mocks.invoke.mockReset());
it("getStatus保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["getStatus"](...[])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("get_grandpa_key_change_status"); });
it('准备换钥时发送明确的联署方式和岗位', async () => {
  await api.buildRequest("44", "public", "SYSTEM_ADINISTRATOR", true, "all_administrators", "合成口令");
  expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("build_grandpa_key_change_request", {
    actorCidNumber: "44", signerPublicKey: "public", submitterRole: "SYSTEM_ADINISTRATOR",
    emergencyRecovery: true, allAdministrators: true, unlockPassword: "合成口令",
  });
});

it('先构建和接受岗位审批，再准备最终交易', async () => {
  await api.approval("draft", { role: "LR", person: "person", account: "public" });
  await api.accept("draft", "approval", "approval-response");
  await api.prepareSubmission("draft");
  expect(mocks.invoke.mock.calls).toEqual([
    ["build_grandpa_key_approval", { draftId: "draft", role: "LR", person: "person" }],
    ["accept_grandpa_key_approval", { draftId: "draft", requestId: "approval", responseJson: "approval-response" }],
    ["prepare_grandpa_key_submission", { draftId: "draft" }],
  ]);
});

it('最终交易提交保留冷签上下文', async () => {
  await api.submit({ requestId: "request", expectedPayloadHash: "digest", signNonce: 3, signBlockNumber: 9 }, "public", "response");
  expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("submit_grandpa_key_change", {
    requestId: "request", expectedPublicKey: "public", expectedPayloadHash: "digest",
    signNonce: 3, signBlockNumber: 9, responseJson: "response",
  });
});
it('IPC失败保留拒绝状态且不自动重放', async()=>{const failure=new Error('合成失败');mocks.invoke.mockRejectedValueOnce(failure);await expect(api["getStatus"](...[])).rejects.toBe(failure);expect(mocks.invoke).toHaveBeenCalledOnce();});
