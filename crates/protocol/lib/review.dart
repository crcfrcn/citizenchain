// 公民App与公民钱包共用的纯Dart审阅实现；动作和字段来自公共登记表。
// Shared pure-Dart review implementation; actions and labels come from the protocol registry.
import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';
import 'dart:io' show InternetAddress;
import 'package:crypto/crypto.dart';
import 'package:pointycastle/digests/blake2b.dart';
import 'model.dart';
export 'model.dart';

// 只承载公开链资料和产品公开地址接口，不持有账户秘密或启动链节点。
// Carries public chain facts and address formatting only; no keys or node lifecycle.
const int maxQrRequestLifetimeSeconds = 300;

abstract interface class ReviewNetwork {
  String get id;
  String get name;
  String get countryCode;
  int? get cc58Format;
  String? get genesisHash;
  String? get tokenSymbol;
  int? get tokenDecimals;
  Map<String, String> get countryName;
  String get title;
}

/// 翻译静态审阅文案及有序公开参数；动态地址、金额和用户文本单独传入。
/// UI translation of static review text and its ordered public arguments.
/// Dynamic addresses, amounts and user text are supplied separately.
typedef ReviewTranslation =
    String Function(String message, List<String> values);

class ReviewContext {
  const ReviewContext({
    this.network,
    required this.networkByGenesis,
    required this.encodeAddress,
    this.translate,
  });
  final ReviewNetwork? network;
  final ReviewNetwork? Function(String?) networkByGenesis;
  final String Function(List<int>, int) encodeAddress;
  final ReviewTranslation? translate;

  String formatText(String message, [List<String> values = const []]) =>
      translate?.call(message, values) ??
      message.replaceAllMapped(RegExp(r'\{arg(\d+)\}'), (match) {
        final index = int.parse(match[1]!);
        return index < values.length ? values[index] : match[0]!;
      });
  ReviewContext withNetwork(ReviewNetwork? value) => ReviewContext(
    network: value,
    networkByGenesis: networkByGenesis,
    encodeAddress: encodeAddress,
    translate: translate,
  );
  static bool isGenesisHash(String? value) =>
      value != null &&
      RegExp(r'^0x[0-9a-f]{64}$').hasMatch(value) &&
      value != '0x${'0' * 64}';
  static bool supportsTransactionVersion(int version) =>
      version > 0 && version < 0xffffffff;
}

class SignReviewRequest {
  SignReviewRequest({
    required this.action,
    required Uint8List payloadBytes,
    required this.signerAccountId,
    required this.expiresAt,
    this.requestId,
    this.algorithmHint = 0,
  }) : payloadBytes = Uint8List.fromList(payloadBytes).asUnmodifiableView();
  final int action;
  final int algorithmHint;
  bool acceptsAlgorithm(int algorithm) =>
      (algorithm == 1 || algorithm == 2) &&
      (algorithmHint == 0 || algorithmHint == algorithm);
  final Uint8List payloadBytes;
  final String signerAccountId;
  final int? expiresAt;
  final String? requestId;
  String get payloadHex =>
      '0x${payloadBytes.map((v) => v.toRadixString(16).padLeft(2, '0')).join()}';
}

/// 离线签名验证结果。 / Offline signature verification results.
class OfflineSignVerification {
  const OfflineSignVerification({
    required this.decoded,
    required this.status,
    required this.actionLabel,
    this.rejectReason,
    this.network,
    this.recipientNetwork,
  });

  final DecodedPayload? decoded;
  final SignDecisionStatus status;
  final String? actionLabel;
  final String? rejectReason;
  final ReviewNetwork? network;

  /// 跨链接收地址按目标链资料显示；未知时保留账户hex。 / Cross-chain receivers use destination metadata, retaining account hex when unknown.
  final ReviewNetwork? recipientNetwork;

  bool get canSign => status == SignDecisionStatus.normal;
}

/// 公民钱包扫码签名只允许两种终态。 / CitizenWallet scan signature only allows two final states.
///
/// normal = 绿色,允许签名；reject = 红色,禁止签名。 / Normal = green, signature allowed; reject = red, signature is prohibited.
/// 不再保留“动作不匹配/解码失败”等独立状态,原因统一放入 rejectReason。 / Independent states such as "action mismatch/decoding failure" are no longer retained, and the reason is uniformly put into rejectReason.
enum SignDecisionStatus { normal, reject }

class QrActions {
  QrActions._();

  static int _code(String key) =>
      GeneratedQrActionRegistry.actionCodeForKey(key)!;

  static int get login => _code('login');
  static int get topup => _code('topup');
  static int get citizenIdentity => _code('citizen_identity');
  static int get citizenOccupy => _code('citizen_occupy');
  static int get citizenRebind => _code('citizen_rebind');
  static int get cidRebind => _code('cid_rebind');
  static int get selfRebindCidAccountId => _code('self_rebind_cid_account_id');
  static int get contactsDelete => _code('contacts_delete');
  static int get switchDefaultAccount => _code('switch_default_account');
  static int get mlsDeviceBind => _code('mls_device_bind');
  static int get publish => _code('publish');
  static int get citizenserveCloudflarePublish =>
      _code('citizenserve_cloudflare_publish');
  static int get nodeDeploy => _code('node_deploy');
  static int get onchinaConfirm => _code('onchina_confirm');
  static int get roleAccess => _code('role_access');
  static int get clearingDecrypt => _code('clearing_decrypt');
  static int get runtimeUpgradeHash => _code('runtime_upgrade_hash');

  /// 广场账户链下动作：Hot 由 CitizenApp 本机签名，Cold 由 CitizenWallet / Square account under-chain action: Hot is signed by CitizenApp, Cold is signed by CitizenWallet
  /// 严格解码后签名；两端使用同一个 0x1D 签名域。 / Strictly decode and sign; use the same 0x1D signature domain at both ends.
  static int get squareAccountAction => _code('square_account_action');

  static int get transferWithRemark => _code('transfer');
  static int get personalCreate => _code('propose_create_personal');
  static int get personalClose => _code('propose_close_personal');
  static int get personalAdminSetChange =>
      _code('propose_personal_admin_set_change');
  static int get resolutionIssuance => _code('propose_issuance');
  static int get finalizeProposal => _code('finalize_proposal');
  static int get retryPassedProposal => _code('retry_passed_proposal');
  static int get cancelPassedProposal => _code('cancel_passed_proposal');
  static int get registerVotingIdentity => _code('register_voting_identity');
  static int get upgradeToCandidateIdentity =>
      _code('upgrade_to_candidate_identity');
  static int get updateVotingIdentity => _code('update_voting_identity');
  static int get updateCandidateIdentity => _code('update_candidate_identity');
  static int get revokeIdentity => _code('revoke_identity');
  static int get occupyCid => _code('occupy_cid');
  static int get adminRebindCidAccountId =>
      _code('admin_rebind_cid_account_id');
  static int get revokeCid => _code('revoke_cid');
  static int get proposeRuntimeUpgrade => _code('propose_runtime_upgrade');
  static int get developerDirectUpgrade => _code('developer_direct_upgrade');
  static int get resolutionDestroy => _code('propose_destroy');
  static int get grandpaKeyChange =>
      _code('propose_emergency_grandpa_key_recovery');
  static int get publicInstitutionClose =>
      _code('propose_close_public_institution');
  static int get publicInstitutionUpdateInfo =>
      _code('update_public_institution_info');
  static int get publicInstitutionAddAccount =>
      _code('add_public_institution_account');
  static int get publicInstitutionGovernance =>
      _code('propose_public_institution_governance');
  static int get publicInstitutionPolicy =>
      _code('propose_public_institution_policy');
  static int get publicInstitutionRegisterRoles =>
      _code('register_public_institution_roles');
  static int get privateInstitutionClose =>
      _code('propose_close_private_institution');
  static int get privateInstitutionUpdateInfo =>
      _code('update_private_institution_info');
  static int get privateInstitutionAddAccount =>
      _code('add_private_institution_account');
  static int get privateInstitutionGovernance =>
      _code('propose_private_institution_governance');
  static int get privateInstitutionPolicy =>
      _code('propose_private_institution_policy');
  static int get privateInstitutionRegisterRoles =>
      _code('register_private_institution_roles');
  static int get multisigTransfer => _code('propose_transfer');
  static int get safetyFundTransfer => _code('propose_safety_fund_transfer');
  static int get sweepToMain => _code('propose_sweep_to_main');
  static int get bindClearingBank => _code('bind_clearing_bank');
  static int get depositClearingBank => _code('deposit_clearing_bank');
  static int get withdrawClearingBank => _code('withdraw_clearing_bank');
  static int get switchClearingBank => _code('switch_clearing_bank');
  static int get proposeL2FeeRate => _code('propose_l2_fee_rate');
  static int get registerClearingBank => _code('register_clearing_bank');
  static int get updateClearingBankEndpoint =>
      _code('update_clearing_bank_endpoint');
  static int get unregisterClearingBank => _code('unregister_clearing_bank');
  static int get internalVote => _code('internal_vote');
  static int get jointVote => _code('joint_vote');
  static int get castReferendum => _code('cast_referendum');
  static int get castPopularVote => _code('cast_popular_vote');
  static int get castMutualVote => _code('cast_mutual_vote');

  // 链上资产 OnchainIssue(23 = 0x17)。动作码与 runtime call_index 一一对应。 / Onchain Assets OnchainIssue(23 = 0x17). The action code corresponds to the runtime call_index one by one.
  static int get proposeAssetIssue => _code('propose_asset_issue');
  static int get proposeAssetMint => _code('propose_asset_mint');
  static int get proposeAssetBurn => _code('propose_asset_burn');
  static int get proposeAssetClose => _code('propose_asset_close');
  static int get proposeAssetTransfer => _code('propose_asset_transfer');
  static int get proposeMonitorFreeze => _code('propose_monitor_freeze');
  static int get proposeMonitorUnfreeze => _code('propose_monitor_unfreeze');
  static int get proposeMonitorConfiscate =>
      _code('propose_monitor_confiscate');
  static int get proposeMonitorForceTransfer =>
      _code('propose_monitor_force_transfer');
  static int get proposeMonitorForceClose =>
      _code('propose_monitor_force_close');

  // 注册局地址目录 Address(33 = 0x21) / Registry Address Directory Address(33 = 0x21)
  static int get setAddressCatalogVersion =>
      _code('set_address_catalog_version');
  static int get setAddressName => _code('set_address_name');
  static int get removeAddressName => _code('remove_address_name');
  static int get setAddress => _code('set_address');
  static int get removeAddress => _code('remove_address');

  // 广场发布、会员订阅与平台调价 Square(34 = 0x22) / Square release, membership subscription and platform price adjustment Square (34 = 0x22)
  static int get publishPost => _code('publish_post');
  static int get subscribe => _code('subscribe');
  static int get cancel => _code('cancel');
  static int get setCreatorPlans => _code('set_creator_plans');
  static int get changeSubscriptionPlan => _code('change_subscription_plan');
  static int get proposeSetPlatformPrice => _code('propose_set_platform_price');
  static int get updateCreatorTierName => _code('update_creator_tier_name');

  // 立法院 Legislation(25 = 0x19) / Legislative Yuan Legislation(25 = 0x19)
  static int get proposeEnactLaw => _code('propose_enact_law');
  static int get proposeAmendLaw => _code('propose_amend_law');
  static int get proposeRepealLaw => _code('propose_repeal_law');

  // 立法投票 LegislationVote(26 = 0x1a) / Legislative Vote LegislationVote(26 = 0x1a)
  static int get castRepresentativeVote => _code('cast_representative_vote');
  static int get castLegislationReferendum => _code('cast_referendum_vote');
  static int get executiveSign => _code('executive_sign');
  static int get overrideSign => _code('override_sign');
  static int get guardVote => _code('guard_vote');

  /// 链交易动作统一按 `(pallet_index << 8) | call_index` 生成。 / The chain transaction action is generated according to `(pallet_index << 8) | call_index`.
  static int chain(int palletIndex, int callIndex) =>
      ((palletIndex & 0xff) << 8) | (callIndex & 0xff);

  static bool isChainAction(int action) => action >= 0x0100;

  /// 注册局首次绑定/换绑的域签名：b.u 留空，d 是带零账户槽的完整授权模板； / The domain signature bound/rebound by the registry for the first time: b.u is left blank, d is the complete authorization template with zero account slot;
  /// 钱包严格解析后原位填入本账户，再按对应 op_tag 签名。 / After the wallet is strictly analyzed, fill in the account in place, and then sign according to the corresponding op_tag.
  static bool isSelfAccountDomainAction(int action) =>
      action == citizenOccupy || action == citizenRebind;

  static bool isBinaryRaw(int action) =>
      action == roleAccess || action == clearingDecrypt;

  static bool isRuntimeHashOnly(int action) =>
      GeneratedQrActionRegistry.isHashOnlyAction(action);

  /// QR 数字动作码对应的 registry 唯一动作名；解码器据此限定无 pallet 前缀的域。 / The unique action name of the registry corresponding to the QR digital action code; the decoder limits the domain without the pallet prefix accordingly.
  static String? actionKeyForCode(int action) =>
      GeneratedQrActionRegistry.actionKeyForCode(action);

  static int fromDecodedAction(String action) {
    // 公民参选身份确认复用 a=2 的公民身份签名域，具体身份等级由 payload 字段展示。 / The citizenship signature domain of a=2 is used to confirm the identity of citizens, and the specific identity level is displayed by the payload field.
    if (action == 'citizen_candidate_identity') {
      return citizenIdentity;
    }
    return GeneratedQrActionRegistry.actionCodeForKey(action) ?? 0;
  }
}

class PalletRegistry {
  const PalletRegistry._();

  // 新坐标从公共生成表读取，不维护第二套28／29号动作表。 / Read new coordinates from the generated source instead of a second action table.
  static int get crosschainPallet =>
      GeneratedQrActionRegistry.actionCodeForKey('crosschain_send')! >> 8;
  static int get assetConversionPallet =>
      GeneratedQrActionRegistry.actionCodeForKey('swap_exact_in')! >> 8;

  // 链上交易模块（4）。 / ---- Onchain (4) ----
  static const int onchainPallet = 4;
  static const int transferWithRemarkCall = 0;

  // ---- VotingEngine (9) · 引擎核心 ---- / ---- VotingEngine (9) · Engine Core ----
  // 仅承载 lifecycle extrinsic:finalize_proposal / retry_passed_proposal / / Only carry lifecycle extrinsic:finalize_proposal / retry_passed_proposal /
  // cancel_passed_proposal。mode-specific 投票 extrinsic 在 InternalVote(20) / / cancel_passed_proposal. Mode-specific voting extrinsic in InternalVote(20) /
  // JointVote(21) sub-pallet。
  static const int votingEnginePallet = 9;

  /// `finalize_proposal(proposal_id)` — 任意人触发终态执行(无需签投票)。 / `finalize_proposal(proposal_id)` - any person triggers the final execution (no need to sign and vote).
  static const int finalizeProposalCall = 3;

  /// `retry_passed_proposal(proposal_id)` — 已通过提案的手动执行入口。 / `retry_passed_proposal(proposal_id)` — The manual execution entrance that has passed the proposal.
  static const int retryPassedProposalCall = 4;

  /// `cancel_passed_proposal(proposal_id, reason)` — 已通过但确认不可执行的提案取消入口。 / `cancel_passed_proposal(proposal_id, reason)` - the cancellation entrance of the proposal that has been approved but confirmed to be unenforceable.
  static const int cancelPassedProposalCall = 5;

  // ---- Identity (10) · 公民链上身份 ---- / ---- Identity (10) · Identity on CitizenChain ----
  static const int identityPallet = 10;

  /// `register_voting_identity(actor_cid_number, payload, citizen_signature)`。
  static const int registerVotingIdentityCall = 0;

  /// `upgrade_to_candidate_identity(actor_cid_number, payload, citizen_signature)`。
  static const int upgradeToCandidateIdentityCall = 1;

  /// `update_voting_identity(actor_cid_number, payload, citizen_signature)`。
  static const int updateVotingIdentityCall = 2;

  /// `update_candidate_identity(actor_cid_number, payload, citizen_signature)`。
  static const int updateCandidateIdentityCall = 3;

  /// `revoke_identity(actor_cid_number, cid_number)`。
  static const int revokeIdentityCall = 4;

  /// `self_occupy_cid(cid_number)`；绑定账户签完整交易，自付费并取得匿名身份。 / `self_occupy_cid(cid_number)`; bind the account to sign the complete transaction, pay for it yourself and obtain an anonymous identity.
  static const int selfOccupyCidCall = 5;

  /// `occupy_cid(actor_cid_number, actor_role_code, cid_number, account_id, expires_at, citizen_signature)`
  /// — 注册局代办「占即绑」；内层 citizen_signature 由用户选择的新账户签名， / — The registry office handles "occupy and bind"; the inner citizen_signature is signed by the new account selected by the user,
  /// 外层 extrinsic 才由注册局管理员账户签名。 / The outer layer extrinsic is signed by the administrator account of the registry.
  static const int occupyCidCall = 6;

  /// `admin_rebind_cid_account_id(actor_cid_number, actor_role_code, cid_number, new_account_id,
  /// expected_binding_revision, expires_at, new_account_signature)`
  /// — 注册局按匿名/实名辖区规则为 CID 换绑钱包账户。链上 call 7 由已删的批量占号顶替。 / — The registry changes the wallet account for CID according to the rules of anonymous/real-name jurisdiction. On-chain call 7 is replaced by a deleted batch account.
  static const int adminRebindCidAccountIdCall = 7;

  /// `revoke_cid(actor_cid_number, cid_number)`
  /// — 注册局吊销 CID 号(墓碑,永不复用；外层 extrinsic 由注册局管理员签名)。 / - The registry cancels the CID number (tombstone, never reused; the outer layer extrinsic is signed by the administrator of the registry).
  static const int revokeCidCall = 8;

  /// 匿名公民号自助换绑；新账户签交易，原账户授权由Runtime独立验签。 / Anonymous citizen account self-service binding; new account signing transaction, the original account is authorized by Runtime independent signature verification.
  static const int selfRebindCidAccountIdCall = 9;

  // ---- InternalVote sub-pallet (20) · 内部投票管理员一人一票 ---- / ---- InternalVote sub-pallet (20) · One vote per person for internal voting administrator ----
  static const int internalVotePallet = 20;

  /// `cast(proposal_id, approve)`。
  static const int internalVoteCall = 0;

  // ---- JointVote sub-pallet (21) · 联合投票(内部投票阶段 + 联合公投)---- / ---- JointVote sub-pallet (21) · Joint voting (internal voting stage + joint referendum)----
  static const int jointVotePallet = 21;

  /// `cast_role_vote(proposal_id, cid_number, voter_role_code, approve)` — 联合投票岗位投票阶段。 / `cast_role_vote(proposal_id, cid_number, voter_role_code, approve)` - the voting stage of the joint voting post.
  static const int jointVoteCall = 0;

  /// `cast_referendum(proposal_id, approve)` — 联合公投阶段,链上按账户读取公民身份。 / `cast_referendum(proposal_id, approve)` - In the joint referendum stage, citizens are read by account on the chain.
  static const int castReferendumCall = 1;

  // call_index 2 永久留洞：联合提案创建时由引擎内联生成全国人口快照。 / call_index 2 Permanent hole: When the joint proposal is created, the engine inline generates a snapshot of the national population.

  // ---- ElectionVote sub-pallet (22) · 普选/互选投票 ---- / ---- ElectionVote sub-pallet (22) · Universal sufrage/mutual voting ----
  static const int electionVotePallet = 22;

  /// `cast_popular_vote(proposal_id, candidate_subject)`。
  static const int castPopularVoteCall = 2;

  /// `cast_mutual_vote(proposal_id, voter_role_code, candidate_subject)`。
  static const int castMutualVoteCall = 3;

  // ---- 业务 pallet:仅承载提案创建入口 ---- / ---- Business pallet: only carry the proposal creation entrance ----
  //
  // 投票统一走 `InternalVote(20).cast(0)`,手动重试/取消统一走 / Vote to go `InternalVote(20).cast(0)`, manually retry/cancel the unified go
  // `VotingEngine(9).retry_passed_proposal(4)` / `cancel_passed_proposal(5)`。

  // ---- Multisig (17) ----
  // call_index 3/4/5 留洞不复用。 / call_index 3/4/5 Leave a hole and do not reuse.
  static const int multisigPallet = 17;
  static const int proposeTransferCall = 0;
  static const int proposeSafetyFundCall = 1;
  static const int proposeSweepCall = 2;

  // ---- 协议升级 Upgrade (12) ---- / ---- Protocol Upgrade (12) ----
  static const int upgradePallet = 12;
  static const int proposeRuntimeUpgradeCall = 0;
  static const int developerDirectUpgradeCall = 2;

  // ---- PublicEntity (30) / PrivateEntity (31) ----
  // 公权机构与私权机构登记管理分别由两个 pallet 承载。 / The registration and management of public authorities and private authorities is carried by two pallets respectively.
  static const int publicEntityPallet = 30;
  static const int privateEntityPallet = 31;
  static const int proposeCloseInstitutionCall = 1;
  // call_index 4 永久留洞：机构 pending 状态由投票引擎终态回调清理。 / call_index 4 permanent hole: the pending status of the institution is cleaned up by the voting engine's final callback.

  // call_index 5 永久关闭：普通机构创建必须改由业务模块提交包含初始岗位、权限、 / call_index 5 Permanently closed: The creation of ordinary institutions must be submitted by the business module, including the initial position, permissions,
  // 任职和投票规则的原子结果，不保留旧直接创建载荷。 / The atomic result of appointment and voting rules; do not retain the old direct-creation payload.
  static const int updateInstitutionInfoCall = 6;
  static const int addInstitutionAccountCall = 7;
  static const int proposeInstitutionGovernanceCall = 8;
  static const int registerInstitutionRolesCall = 9;

  /// 普通机构原生权限及共同阈值政策。 / The original authority and common threshold policy of ordinary institutions.
  static const int proposeInstitutionPolicyCall = 11;

  // ---- Personal (7) · 个人多签生命周期与成员治理 ---- / ---- Personal (7) · Personal multi-sign lifecycle and member governance ----
  // 个人多签独立 pallet,MODULE_TAG = b"per-mgmt", / Individual multi-sign independent pallet,MODULE_TAG = b"per-mgmt",
  // ACTION enum 独立命名空间(ACTION_CREATE=0/ACTION_CLOSE=1)。 / ACTION enum independent namespace (ACTION_CREATE=0/ACTION_CLOSE=1).
  // propose_create(account_name, admins, regular_threshold, amount):
  // admins_len由名单长度派生，普通阈值允许1..N，创建仍须全员通过。 / Admins_len is derived from the length of the list, and the ordinary threshold allows 1.. N, the creation still needs to be approved by all employees.
  static const int personalPallet = 7;
  static const int proposeCreatePersonalCall = 0;
  static const int proposeClosePersonalCall = 1;
  // call_index 2 永久留洞：个人多签 pending 状态由投票引擎终态回调清理。 / call_index 2 permanent hole: the pending status of the individual's multiple signatures is cleaned up by the voting engine's final callback.

  static const int proposePersonalAdminSetChangeCall = 3;
  // pallet 29 已关闭，不保留个人成员调用入口。 / Pallet 29 has been closed, and the individual member call entrance is not retained.

  // ---- Destroy (13) ----
  // call_index 1 留洞不复用。 / call_index 1 Leave a hole and do not reuse.
  static const int destroyPallet = 13;
  static const int proposeDestroyCall = 0;

  static bool isPersonalAdminSetChangeCall(int palletIndex, int callIndex) {
    return palletIndex == personalPallet &&
        callIndex == proposePersonalAdminSetChangeCall;
  }

  // GRANDPA密钥模块（15）。 / ---- GrandpaKey (15) ----
  static const int grandpaKeyPallet = 15;
  static const int proposeEmergencyGrandpaKeyRecoveryCall = 0;
  static const int scheduleGrandpaKeyRotationCall = 1;

  // ---- FullnodeIssue (6) · 有意不登记 ---- / ---- FullnodeIssue (6) · Intentionally not to register ----
  // 链端 pallet_index=6 承载 bind_reward_account(0) / rebind_reward_account(1), / Chain end pallet_index=6 carry bind_reward_account(0) / rebind_reward_account(1),
  // 由矿工(citizenchain 桌面全节点)用其 PoW 热钥自签绑定奖励账户,不经冷钱包扫码冷签。 / The miner (citizenchain desktop full node) uses its PoW hot key to self-sign and bind the reward account, and scan the code without the cold wallet.
  // 故此处刻意不登记该 pallet/call——冷钱包扫到它会按两色严格模式判为无法识别而红拒(拒签), / Therefore, deliberately do not register the pallet/call here - the cold wallet scans that it will be judged as unrecognizable according to the two-color strict mode and red refusal (reject),
  // 属预期行为(冷钱包不签矿工绑定交易),不是遗漏。 / It is an expected behavior (the cold wallet does not sign the miner binding transaction), which is not an omission.

  // ---- ResolutionIssue (8) ----
  static const int resolutionIssuePallet = 8;
  static const int proposeIssuanceCall = 0;

  // ---- OnchainIssue (23) · 链上发行代币(Plain FT) ---- / ---- OnchainIssue (23) · Plain FT ----
  // call_index 5..=9 / 15+ 留洞不复用(永久 ABI)。 / call_index 5.. =9 / 15+ Leave a hole and do not reuse (permanent ABI).
  // 业务调用走 propose_X(InternalVote),监管调用走 propose_monitor_X(JointVote)。 / Business calls go to propose_X (InternalVote), and regulatory calls go to propose_monitor_X(JointVote).
  // 十个调用都以 actor_cid_number 开头；仅 propose_issue 紧随 / Ten calls begin with actor_cid_number; only propose_issue follows
  // execution_account_id，机构身份不得从该账户反推。 / execution_account_id, the institutional identity shall not be pushed back from the account.
  // 投票/重试/取消统一走 InternalVote(20)/JointVote(21)/VotingEngine(9.4/9.5)。 / Vote/retry/cancel unified InternalVote(20)/JointVote(21)/VotingEngine(9.4/9.5).
  static const int onchainIssuePallet = 23;
  // 业务 propose / Business propose
  static const int proposeIssueCall = 0;
  static const int proposeMintCall = 1;
  static const int proposeBurnCall = 2;
  static const int proposeCloseAssetCall = 3;
  static const int proposeAssetTransferCall = 4;
  // 监管 propose(NRC,JointVote) / Supervision propose(NRC,JointVote)
  static const int proposeMonitorFreezeCall = 10;
  static const int proposeMonitorUnfreezeCall = 11;
  static const int proposeMonitorConfiscateCall = 12;
  static const int proposeMonitorForceTransferCall = 13;
  static const int proposeMonitorForceCloseCall = 14;

  // ---- Legislation (25) · 立法院(立法/修法/废法发起)---- / ---- Legislation (25) · Legislative Yuan (Initiated by Legislation/Amendment/Abolition)----
  // 法律结构化上链(章>节>条>款),发起类提案 QR 由节点端生成,冷钱包仅解码核对。 / Legally structured on-chain (chapter>section>article>section), the QR of initiating proposals is generated by the node end, and the cold wallet is only decoded and checked.
  // 投票/签署统一走 LegislationVote(26),本 pallet 仅承载 3 条 propose_X。 / Vote/sign unified LegislationVote(26), this pallet only carries 3 propose_X.
  static const int legislationPallet = 25;
  static const int proposeEnactLawCall = 0;
  static const int proposeAmendLawCall = 1;
  static const int proposeRepealLawCall = 2;

  // ---- LegislationVote (26) · 立法专属投票引擎 ---- / ---- LegislationVote (26) · Legislative exclusive voting engine ----
  // 立法投票阶段：代表机构表决 / 特别案公投 / 行政签署 / 三人会签 / 护宪终审。 / Legislative voting stage: voting by the representative body / referendum on special cases / administrative signature / three-person signature / constitutional protection final judgment.
  static const int legislationVotePallet = 26;
  // call_index 0 永久留洞：特别案提案创建时由引擎按 actor CID 内联生成快照。 / call_index 0 permanent hole: When the special case proposal is created, the engine generates a snapshot according to the actor CID inline.
  static const int castRepresentativeVoteCall = 1;
  static const int castLegislationReferendumCall = 2;
  static const int executiveSignCall = 3;
  static const int overrideSignCall = 4;
  static const int guardVoteCall = 5;

  // ---- Offchain (19) · 清算行 L2 体系 ---- / ---- Offchain (19) · Clearing line L2 system ----
  static const int offchainPallet = 19;
  static const int bindClearingBankCall = 30;
  static const int depositCall = 31;
  static const int withdrawCall = 32;
  static const int switchBankCall = 33;
  static const int submitOffchainBatchCall = 34;
  static const int proposeL2FeeRateCall = 40;
  static const int setMaxL2FeeRateCall = 41;
  static const int registerClearingBankCall = 50;
  static const int updateClearingBankEndpointCall = 51;
  static const int unregisterClearingBankCall = 52;

  // ---- Address (33) · 注册局地址目录 ---- / ---- Address (33) · Registry Address Catalog ----
  static const int addressPallet = 33;
  static const int setAddressCatalogVersionCall = 0;
  static const int setAddressNameCall = 1;
  static const int removeAddressNameCall = 2;
  static const int setAddressCall = 3;
  static const int removeAddressCall = 4;

  // Revive(35) 不登记冷签动作。现有 sr25519/QR_V1 不能提交 Ethereum 包装或 / Revive(35) does not register the cold signature action. The existing sr25519/QR_V1 cannot be submitted to Ethereum packaging or
  // SetOrigin 转换入口；普通 call/upload/map_account 亦不属于本钱包签名范围。 / SetOrigin conversion entrance; ordinary call/upload/map_account is also not within the scope of this wallet signature.
  // 未识别请求必须红色拒签，禁止仅因存在 pallet35 就按原生交易签名。 / Unidentified requests must be rejected in red, and it is forbidden to sign according to the original transaction just because of the existence of pallet35.

  // ---- Square (34) · 广场发布与会员订阅 ---- / ---- Square (34) · Square Release and Member Subscription ----
  static const int squarePallet = 34;
  static const int publishPostCall = 0;
  static const int subscribeCall = 1;
  static const int cancelSubscriptionCall = 2;
  static const int setCreatorPlansCall = 3;
  static const int changeSubscriptionPlanCall = 4;
  static const int proposeSetPlatformPriceCall = 5;
  static const int updateCreatorTierNameCall = 6;
}

// 表示并分类公民链机构码，供离线治理权限审阅使用。 / Indicate and classify the CitizenChain institution code for offline governance authority review.

/// 机构码(CID institution_code)冷钱包端表示与治理分类，由本文件 InstitutionCode 定义。 / InstitutionCode in this file defines the cold-wallet representation and governance classification of CID institution_code values.
///
/// (铁律): / (Iron Law):
/// 本文件逐字镜像链端 `primitives::cid::code`(同一套 104 码)。链上治理用 / This file mirrors the chain terminal `primitives::cid::code` (the same set of 104 codes). For on-chain management
/// 4 字节 `institution_code`([u8;4] 原始码字节,3 字符码右补 `0`)。 / 4 bytes `institution_code`([u8;4] source code byte, 3 character code right supplement `0`).
/// 冷钱包离线解码用本文件的纯函数从机构码派生治理分类 / Cold wallet offline decoding uses the pure function of this file to derive governance classification from the institutional code.
/// (是不是固定治理档 / 个人多签 / 机构账户),绝不另立第二套分类。 / (Is it a fixed governance file/individual multi-signature/institutional account), never set up a second set of classification.
///
/// 字节表示:机构码是 3~4 个大写 ASCII 字符,统一用 4 字节,3 字符码右补 `0`: / Byte representation: The institutional code is 3 to 4 capital ASCII characters, 4 bytes are uniformly used, and the 3 character code is right supplemented with `0`:
///   NRC → [78,82,67,0]  CGOV → [67,71,79,86]  PMUL → [80,77,85,76]
class InstitutionCode {
  const InstitutionCode._();
  // 治理相关机构码常量(4 字节,3 字符码末位补 0) / Governance-related institutional code constants (4 bytes, 3 character code last bit supplement 0)
  /// 国家储委会(固定治理档)。"NRC\0"。 / National Reserve Commission (fixed governance file). NRC\0".
  static const List<int> nrc = [78, 82, 67, 0];

  /// 省公民储备委员会(固定治理档)。"PRC\0"。 / Provincial Citizen Reserve Committee (fixed governance file). PRC\0".
  static const List<int> prc = [80, 82, 67, 0];

  /// 省公民储备银行(固定治理档)。"PRB\0"。 / Provincial Citizen Reserve Bank (fixed governance file)." PRB\0".
  static const List<int> prb = [80, 82, 66, 0];

  /// 个人多签账户(不发号,仅链上/后端分类常量)。"PMUL"。 / Individual multi-sign account (no number, only on-chain/back-end classification constant). PMUL".
  static const List<int> pmul = [80, 77, 85, 76];
  // 字节 ↔ 字符串 / Byte ↔ String
  /// 取前 4 字节,去掉尾部 0 字节,UTF-8 → 大写字符串。 / Take the first 4 bytes, remove the last 0 bytes, UTF-8 → capital string.
  static String codeToString(List<int> bytes) {
    var end = bytes.length < 4 ? bytes.length : 4;
    while (end > 0 && bytes[end - 1] == 0) {
      end--;
    }
    if (end == 0) {
      return '';
    }
    return utf8
        .decode(bytes.sublist(0, end), allowMalformed: true)
        .toUpperCase();
  }

  /// 字符串机构码 → 4 字节(右补 0,超 4 截断)。 / String mechanism code → 4 bytes (right supplement 0, more than 4 truncated).
  static List<int> codeBytes(String code) {
    final raw = utf8.encode(code.toUpperCase());
    final out = Uint8List(4);
    for (var i = 0; i < 4 && i < raw.length; i++) {
      out[i] = raw[i];
    }
    return out;
  }

  // 机构码分类清单(与链端 PUBLIC/PRIVATE/UNINCORPORATED 同源) / Organization code classification list (same source as the chain-end PUBLIC/PRIVATE/UNINCORPORATED)
  /// 公权法人机构码(A 国家级 38 + B 省级 17 + C 市级 17 + D 镇级 14 + 公立大学/学校 2)= 88。 / Public legal person code (A national level 38 + B provincial level 17 + C municipal level 17 + D town level 14 + public university/school 2) = 88.
  static const Set<String> _publicLegalCodes = <String>{
    // A 国家级单体(38) / A National Monomer (38)
    'PRS', 'FSC', 'FIB', 'FSS', 'FPR', 'FRG', 'MFA', 'MDF',
    'ARM', 'NAV', 'AIR', 'SPF', 'JOS', 'ARC', 'NVC', 'AFC',
    'SFC', 'MHS', 'NGB', 'NGC', 'MCW', 'FDA', 'MHU', 'MAG',
    'MCM', 'MFT', 'MEN', 'MTR', 'NLG', 'NSN', 'NRP', 'NJD',
    'NSP', 'FAC', 'FAU', 'FIV', 'NED', 'NRC',
    // B 省级类型(17) / B Provincial type (17)
    'PGV', 'PLG', 'PSN', 'PRP', 'PJD', 'PSP', 'PRC', 'PRB',
    'PDF', 'PHS', 'PCW', 'PHU', 'PAG', 'PCM', 'PFT', 'PEN',
    'PTR',
    // C 市级类型(17) / C Municipal type (17)
    'CGOV', 'CLEG', 'CSUP', 'CJUD', 'CEDU', 'CSLF', 'CDEF', 'CHSC', 'CCWF',
    'CHUD', 'CAGR', 'CCOM', 'CFIN', 'CENR', 'CTRN', 'CREG', 'CPOL',
    // D 镇级类型(14) / D Town-level type (14)
    'TGOV', 'TCWF', 'THUD', 'TAGR', 'TFIN', 'TDEF', 'THSC', 'TCOM', 'TENR',
    'TTRN', 'TPOL', 'TSLF', 'TSUP', 'TJUD',
    // 公立大学 / 公立学校 / Public universities / public schools
    'GUN', 'GSCH',
  };

  /// 私权法人机构码(有限合伙/股权/股份/公益/注册协会 + 私立/教会大学/学校)= 9。 / Private legal person code (limited partnership/equity/shares/public welfare/registered association + private/church university/school) = 9.
  static const Set<String> _privateLegalCodes = <String>{
    'SFLP',
    'SFGQ',
    'SFGF',
    'SFGY',
    'SFAS',
    'SUN',
    'JUN',
    'SFSC',
    'JSCH',
  };

  /// 非法人机构码(个体经营/无限合伙/非法人组织)= 3。 / Unincorporated organization code (self-employed/unlimited partnership/unincorporated organization) = 3.
  static const Set<String> _unincorporatedCodes = <String>{
    'SFGT',
    'SFGP',
    'UNIN',
  };
  // 治理策略派生(纯函数,冷钱包唯一分类来源) / Derivation of governance strategy (pure function, the only classification source of cold wallet)
  /// 是否为固定治理档机构码(国家储委会/省储委会/省储行/联邦注册局/国家司法院)。 / Whether it is a fixed governance file institution code (National Reserve Commission/Provincial Reserve Bank/Provincial Reserve Bank/Federal Registry/National Court of Justice).
  static bool isFixedGovernance(String code) {
    return code == 'NRC' ||
        code == 'PRC' ||
        code == 'PRB' ||
        code == 'FRG' ||
        code == 'NJD';
  }

  /// 是否为个人多签账户机构码(PMUL)。 / Whether to sign the account institution code (PMUL) for an individual.
  static bool isPersonal(String code) {
    return code == 'PMUL';
  }

  /// 是否为公权法人机构码。 / Whether it is a public legal entity code.
  static bool isPublicLegal(String code) => _publicLegalCodes.contains(code);

  /// 是否为私权法人机构码。 / Whether it is a private legal person code.
  static bool isPrivateLegal(String code) => _privateLegalCodes.contains(code);

  /// 是否为非法人机构码。 / Whether it is an unincorporated institution code.
  static bool isUnincorporated(String code) =>
      _unincorporatedCodes.contains(code);

  /// 是否为机构账户机构码(公权/私权/非法人法人实体,经实体生命周期模块注册多签)。 / Whether it is an institutional account institution code (public rights/private rights/incorporated legal entities, registered through the entity lifecycle module).
  ///
  /// 个人/个人多签不算机构账户; / Individual/personal multi-signature does not count as an institutional account;
  /// 固定治理档(NRC/PRC/PRB/FRG/NJD)是 china 内建创世账户,走固定治理路径,也不算机构账户。 / Fixed governance file (NRC/PRC/PRB/FRG/NJD) is a china built-in Genesis account. If you take a fixed governance path, it is not an institutional account.
  static bool isInstitution(String code) {
    if (isFixedGovernance(code)) {
      return false;
    }
    return isPublicLegal(code) ||
        isPrivateLegal(code) ||
        _unincorporatedCodes.contains(code);
  }

  /// 是否为注册多签动态阈值账户机构码(个人多签 或 机构账户)。 / Whether it is a registered multi-sign dynamic threshold account institution code (individual multi-sign or institutional account).
  /// 固定治理档不在内。镜像链端 `is_registered_multisig_code`。 / The fixed governance file is not in it. Mirror chain terminal `is_registered_multisig_code`.
  static bool isRegisteredMultisig(String code) {
    return isPersonal(code) || isInstitution(code);
  }

  /// 机构码人机展示标签:固定治理档/个人多签特化为中文名,其余返回码字符串本身。 / Organization code man-machine display label: fixed governance file/personal multi-sign specialization into Chinese name, and the rest returns the code string itself.
  static String codeLabel(String code) {
    switch (code) {
      case 'NRC':
        return '国家储委会';
      case 'PRC':
        return '省储委会';
      case 'PRB':
        return '省储行';
      case 'FRG':
        return '联邦注册局';
      case 'NJD':
        return '国家司法院';
      case 'PMUL':
        return '个人多签';
      default:
        return code;
    }
  }
}

/// payload_hex 中 call data 的解码结果。 / The decoding result of call data in payload_hex.
///
/// 离线设备用此结果向用户展示交易详情，并把解出的动作与 / The offline device uses this result to show the transaction details to the user, and the solved action and
/// QR_V1 `b.a` 数字动作码交叉比对。 / QR_V1 `b.a` digital action code cross-comparion.
class DecodedPayload {
  const DecodedPayload({
    required this.action,
    required this.summary,
    required this.fields,
    Map<String, String>? reviewFields,
  }) : reviewFields = reviewFields ?? fields;

  /// 动作标识，供本地动作码表映射和确认页展示使用。 / Action identification is used for local action code table mapping and confirmation page display.
  final String action;

  /// 一句话摘要。 / A summary of one sentence.
  final String summary;

  /// 结构化机器字段，用于从 payload 独立验真。 / Structured machine fields are used to verify independently from payload.
  final Map<String, String> fields;

  /// 用户确认页展示字段。 / The user confirmation page displays the field.
  ///
  /// `fields` 保留独立验真的机器字段(账户为 0x hex 公钥,供跨端逐字节验真); / `fields` retains the machine field for independent verification (the account is 0x hex public key, for cross-terminal byte-by-byte authentication);
  /// `reviewFields` 只放人能判断的中文业务信息。到 UI 层由 signing/labels.dart 统一 / reviewFields contains only business information that users can assess in Chinese; signing/labels.dart consistently handles the UI conversion
  /// 把账户字段(`account_id`/`*_account_id`)的 hex 渲染成 CC58 地址 —— 人看的 / Render the hex of the account field (`account_id`/`*_account_id`) into a CC58 address - people see
  /// 地方一律 CC58,hex 公钥只给系统用;`*_public_key`/`*_hash` 按明确标注保持 hex。 / All places are CC58, hex public key is only for the system; `*_public_key`/`*_hash` maintain hex according to the clear label.
  final Map<String, String> reviewFields;
}

/// 完整 Substrate `SigningPayload` 尾部携带的链身份与交易编码版本。 / Complete Substrate `SigningPayload` tail carries the chain identity and transaction code version.
class SigningPayloadContext {
  const SigningPayloadContext({
    required this.genesisHash,
    required this.specVersion,
    required this.transactionVersion,
  });

  final String genesisHash;
  final int specVersion;
  final int transactionVersion;
}

/// 注册局首次绑定/换绑域签名 QR 中的完整授权模板。 / The complete authorization template in the QR of the registry's first binding/re-binding domain signature.
///
/// 生成端把待绑定账户槽写成 32 字节零；钱包只能在严格解码全部字段且无尾字节后， / The generation end writes the account slot to be bound as a 32-byte coin; the wallet can only be strictly decoded after all the fields and there are no tail bytes,
/// 把所选账户填回原槽位。禁止恢复已经删除的末尾拼接载荷。 / Fill in the selected account back to the original slot. It is forbidden to restore the deleted end splicing load.
class DecodedCidAccountAuthorizationTemplate {
  DecodedCidAccountAuthorizationTemplate._({
    required Uint8List payload,
    required this.genesisHash,
    required this.cidNumber,
    required this.currentAccountId,
    required this.expectedBindingRevision,
    required this.expiresAt,
    required int accountOffset,
  }) : _payload = Uint8List.fromList(payload),
       _accountOffset = accountOffset;

  final Uint8List _payload;
  final int _accountOffset;
  final String genesisHash;
  final String cidNumber;
  final String? currentAccountId;
  final int expectedBindingRevision;
  final int expiresAt;

  /// 用所选账户替换零槽并返回与 Runtime 授权结构逐字节一致的 SCALE。 / Replace the zero slot with the selected account and return the SCALE that is consistent with the Runtime authorization structure by byte.
  ///
  /// 换绑时新账户不得等于当前绑定账户；失败返回 null，调用端必须红色拒绝。 / When changing the binding, the new account shall not be equal to the current binding account; if it fails, null will be returned, and the caller must be rejected in red.
  Uint8List? materialize(Uint8List accountId) {
    if (accountId.length != 32) {
      return null;
    }
    final chainCurrentAccountId = currentAccountId;
    if (chainCurrentAccountId != null &&
        chainCurrentAccountId == PayloadDecoder._bytesToLowerHex(accountId)) {
      return null;
    }
    final out = Uint8List.fromList(_payload);
    out.setRange(_accountOffset, _accountOffset + 32, accountId);
    return out;
  }
}

/// 个人多签成员的钱包端解码结果。 / The decoding result of the wallet end of the individual multi-signing member.
///
/// 字段名与 runtime、CitizenApp 完全一致；账户是唯一授权与去重 / The field name is exactly the same as runtime and CitizenApp; the account is the only authorized and de-weighted
/// 字段，姓、名只在确认页按中文顺序合并显示。 / Fields, surname and first name are only displayed in Chinese order on the confirmation page.
typedef _DecodedAdminPerson = ({
  Uint8List accountBytes,
  String accountId,
  String familyName,
  String givenName,
});

/// SCALE call data 解码器。 / SCALE call data decoder.
///
/// 根据 pallet_index + call_index 识别已知交易类型， / Identify known transaction types according to pallet_index + call_index,
/// 从 call data 中提取关键字段并生成人可读摘要。 / Extract key fields from call data and generate human-readable abstracts.
///
/// 注意：此解码器工作在 call data 层面（即 SigningPayload.method）， / Note: This decoder works at the call data level (i.e. SigningPayload.method),
/// 而非完整的 SigningPayload 编码。sign_request 中的 payload_hex / Instead of the complete SigningPayload encoding. payload_hex in sign_request
/// 是完整的 SigningPayload 编码，call data 位于其头部。 / It is a complete SigningPayload encoding, and the call data is located at its head.
///
/// 目前仅支持高风险交易类型，不支持的返回 null。 / At present, only high-risk transaction types are supported, and null returns are not supported.
class PayloadDecoder {
  /// CC58 地址前缀。 / CC58 address prefix.
  // 同步解码的局部上下文，不读取地址显示偏好。 / Request-local decoding context.
  static final Object _contextKey = Object();
  static ReviewContext get _context =>
      Zone.current[_contextKey] as ReviewContext;
  static ReviewNetwork? get _network => _context.network;
  static String get _unit => _network?.tokenSymbol == 'GMB'
      ? _text('元')
      : (_network?.tokenSymbol ?? _text('原生资产'));
  static String _text(String message, [List<String> values = const []]) =>
      _context.formatText(message, values);
  static String _address(List<int> account) => _network?.cc58Format == null
      ? _bytesToLowerHex(Uint8List.fromList(account))
      : _context.encodeAddress(account, _network!.cc58Format!);

  /// 固定审阅展示值统一来自 qr-protocol 生成表；decoder 只提供动态字段。 / The fixed review display value is unified from the qr-protocol generation table; decoder only provides dynamic fields.
  static String _reviewValue(String fieldKey, Map<String, String> values) {
    final template = GeneratedQrActionRegistry.fieldValueZhByKey[fieldKey];
    if (template == null) return '';
    final fields = <String>[];
    final message = template.replaceAllMapped(RegExp(r'\{([a-z_]+)\}'), (
      match,
    ) {
      final index = fields.length;
      fields.add(values[match[1]] ?? match[0]!);
      return '{arg$index}';
    });
    return _text(message, fields);
  }

  /// 尝试从 payload_hex 中解码交易信息。 / Try to decode the transaction information from payload_hex.
  ///
  /// [payloadHex] 为完整 SigningPayload 编码的 hex 字符串。 / [payloadHex] a hex string encoded for the complete SigningPayload.
  /// call data 从 payload 起始位置开始，以 pallet_index 和 call_index 为前两字节。 / Call data starts from the starting position of payload, with pallet_index and call_index as the first two bytes.
  ///
  /// 返回 null 表示无法识别或解码失败 → strict 模式下 Reject → 禁止签名。 / Returning null means unable to recognize or decoding failure → Reject → prohibit signature in strict mode.
  // 二进制前缀域: / Binary prefix domain:
  //   ROLE_ACCESS → 前 4 字节 GMB(3B) || 0x18 / ROLE_ACCESS → First 4 bytes GMB(3B) || 0x18
  //   CLEARING_DECRYPT        → 前 4 字节 GMB(3B) || 0x19 / CLEARING_DECRYPT → First 4 bytes GMB(3B) || 0x19
  // 这两个域签的是**原始可解析字节**:冷钱包对整段 payloadHex 直接 sr25519 签名, / These two domain signatures are **original parsable bytes**: cold wallet directly sr25519 to the whole payloadHex,
  // 本 decoder 仅读 4 字节前缀跳过 + 按偏移取字段展示。与 / This decoder only reads the 4-byte prefix skip + display the field by offset. Give
  // primitives::sign::signing_message(blake2_256(GMB||op_tag||SCALE)) 的哈希域 / Hash domain of primitives::sign::signing_message(blake2_256(GMB||op_tag||SCALE))
  // 结构不同(它们不进 SIGN_OP_TAGS,不走 signingMessage)。 / The structure is different (they don't enter SIGN_OP_TAGS, don't go to signingMessage).
  //
  // 四方逐字节锁步(node 构造 / node 验签解析 / 本 decoder 解码 / CitizenApp 构造): / Four-way byte-by-byte locking step (node construction / node signature verification analysis / this decoder decoding / CitizenApp construction):
  //   - citizenchain node: governance/roles/activation.rs(build/decode)、
  //     transaction/.../settlement/admin_unlock.rs(build_challenge_payload)
  //   - CitizenApp通过SDK的roleAccess/clearingDecrypt唯一编码原语构造。 / - CitizenApp is constructed through the roleAccess/clearingDecrypt unique encoding original language of SDK.
  // 金标布局: citizenchain/runtime/primitives/tests/fixtures/ / Golden fixtures layout: citizenchain/runtime/primitives/tests/fixtures/
  //   binary.json(本仓副本 test/signing/binary.json)。 / Binary.json (copy of this warehouse test/signing/binary.json).
  //
  // 前缀 = core_const::GMB(0x47 0x4D 0x42)|| op_tag(1B)。单源对齐 / Prefix = core_const::GMB(0x47 0x4D 0x42)|| op_tag(1B). Single-source alignment
  // primitives::sign::binary_domain_prefix / BINARY_PREFIX_LEN。

  /// 二进制前缀域 GMB 域分隔符(3 字节 ASCII),单源对齐 core_const::GMB。 / Binary prefix domain GMB domain separator (3 bytes ASCII), single source alignment core_const::GMB.
  static const _gmbPrefix = [0x47, 0x4D, 0x42]; // "GMB"

  /// 二进制前缀域统一前缀长度 = GMB(3B) + op_tag(1B) = 4(对齐 BINARY_PREFIX_LEN)。 / Binary prefix domain unified prefix length = GMB(3B) + op_tag(1B) = 4 (align BINARY_PREFIX_LEN).
  static const _binaryPrefixLen = 4;

  /// 机构 CID 固定槽长度，与 primitives::core_const::CID_NUMBER_MAX_BYTES 对齐。 / Mechanism CID fixed slot length, aligned with primitives::core_const::CID_NUMBER_MAX_BYTES.
  static const _institutionCidSlotLen = 32;

  /// 对齐 primitives::sign::ROLE_ACCESS_PAYLOAD_LEN。 / Align primitives::sign::ROLE_ACCESS_PAYLOAD_LEN.
  static const _roleAccessPayloadLen =
      _binaryPrefixLen + _institutionCidSlotLen + 4 + 1 + 32 + 8 + 16;

  /// 对齐 primitives::sign::CLEARING_DECRYPT_PAYLOAD_LEN。 / Align primitives::sign::CLEARING_DECRYPT_PAYLOAD_LEN.
  static const _clearingDecryptPayloadLen =
      _binaryPrefixLen + _institutionCidSlotLen + 32 + 8 + 16;

  /// ROLE_ACCESS op_tag(对齐 OP_SIGN_ROLE_ACCESS)。 / ROLE_ACCESS op_tag (align OP_SIGN_ROLE_ACCESS).
  static const _opSignRoleAccess = 0x18;

  /// CLEARING_DECRYPT op_tag(对齐 OP_SIGN_CLEARING_DECRYPT)。 / CLEARING_DECRYPT op_tag (align OP_SIGN_CLEARING_DECRYPT).
  static const _opSignClearingDecrypt = 0x19;

  /// ROLE_ACCESS 4 字节二进制前缀 GMB || 0x18。 / ROLE_ACCESS 4-byte binary prefix GMB || 0x18.
  static final _roleAccessPrefix = Uint8List.fromList([
    ..._gmbPrefix,
    _opSignRoleAccess,
  ]);

  /// CLEARING_DECRYPT 4 字节二进制前缀 GMB || 0x19。 / CLEARING_DECRYPT 4-byte binary prefix GMB || 0x19.
  static final _clearingDecryptPrefix = Uint8List.fromList([
    ..._gmbPrefix,
    _opSignClearingDecrypt,
  ]);
  // 'onchina_admin_governance' 是链上中国岗位人员确认 payload 的业务域(JSON / 'onchina_admin_governance' is the business domain of Chinese position personnel on the chain to confirm payload (JSON
  // envelope 的 domain 字段值),只用于**识别与展示**;签名字节另由 qr_signer 走 / The domain field value of envelope), is only used for **identification and display**; the signature byte is also used by qr_signer
  // signing_message(OP_SIGN_ONCHINA_CONFIRM=0x20, 整段 JSON UTF-8) 构造。 / signing_message(OP_SIGN_ONCHINA_CONFIRM=0x20, whole JSON UTF-8) construction.
  // 2026-08-06 之前这段 JSON 是裸文本直签,域分离只靠本字符串字段 —— 已收敛。 / Before 2026-08-06, this JSON was a naked text direct signature, and the domain separation only depended on this string field - it has converged.
  static const String _onchinaConfirmActionDomain = 'onchina_admin_governance';

  static DecodedPayload? _decodeContactsDelete(Uint8List raw) {
    try {
      final text = utf8.decode(raw);
      final data = jsonDecode(text);
      if (data is! Map<String, dynamic> ||
          data.length != 6 ||
          data['scope'] != 'citizenapp.contacts.delete.v1' ||
          data['cid_number'] is! String ||
          data['account_id'] is! String ||
          data['bind_rev'] is! int ||
          (data['bind_rev'] as int) <= 0 ||
          data['batch_id'] is! String ||
          !RegExp(r'^[0-9a-f]{32}$').hasMatch(data['batch_id'] as String) ||
          data['contacts'] is! List ||
          jsonEncode(data) != text) {
        return null;
      }
      final contacts = data['contacts'] as List;
      if (contacts.isEmpty || contacts.length > 128) {
        return null;
      }
      var previous = '';
      final review = <String>[];
      for (final item in contacts) {
        if (item is! Map ||
            item.length != 2 ||
            item['cid_number'] is! String ||
            item['change_version'] is! int) {
          return null;
        }
        final cid = item['cid_number'] as String,
            version = item['change_version'] as int;
        if (!RegExp(r'^[A-Za-z0-9][A-Za-z0-9-]{0,31}$').hasMatch(cid) ||
            cid.compareTo(previous) <= 0 ||
            cid == data['cid_number'] ||
            version < 0 ||
            version >= 9007199254740991) {
          return null;
        }
        previous = cid;
        review.add('$cid（版本 $version）');
      }
      final fields = <String, String>{
        'cid_number': data['cid_number'] as String,
        'account_id': data['account_id'] as String,
        'binding_revision': '${data['bind_rev']}',
        'batch_id': data['batch_id'] as String,
        'contact_list': review.join('\n'),
      };
      return DecodedPayload(
        action: 'contacts_delete',
        summary: _text("删除 {arg0} 位联系人", [(contacts.length).toString()]),
        fields: fields,
      );
    } on Object {
      return null;
    }
  }

  static DecodedPayload? decode(
    String payloadHex, {
    String? expectedAction,
    required ReviewContext context,
  }) => runZoned(
    () => _decode(payloadHex, expectedAction: expectedAction),
    zoneValues: {_contextKey: context},
  );

  static DecodedPayload? _decode(String payloadHex, {String? expectedAction}) {
    // 先尝试解码非链上交易：岗位访问 / 清算解密 challenge。 / Try to decode non-on-chain transactions first: job access / liquidation decryption challenge.
    try {
      final raw = _hexToBytes(payloadHex);
      final adminAction = _decodeOnchinaConfirmAction(raw);
      if (adminAction != null) {
        return adminAction;
      }
      // 该本机授权没有 pallet/call 前缀，必须由 QR_V1 已登记动作限定后再解码， / The local authorization has no pallet/call prefix, and must be decoded by QR_V1 registered action qualification.
      // 防止长度恰好相同的链交易被误识别为默认账户切换。 / Prevent chain transactions of exactly the same length from being mistakenly identified as default account switching.
      if (expectedAction == 'contacts_delete') {
        return _decodeContactsDelete(raw);
      }
      if (expectedAction == 'topup') {
        return _decodeTopup(raw);
      }
      if (expectedAction == 'cid_rebind') {
        return _decodeCidRebind(raw);
      }
      if (expectedAction == 'citizen_occupy') {
        return _decodeBindingConsent(raw);
      }
      if (expectedAction == 'citizen_rebind') {
        return _decodeRegistrarConsent(raw);
      }
      if (expectedAction == 'switch_default_account') {
        final defaultAccountSwitch = _decodeSwitchDefaultAccount(raw);
        if (defaultAccountSwitch != null) {
          return defaultAccountSwitch;
        }
      }
      if (expectedAction == 'mls_device_bind') {
        final deviceBinding = _decodeMlsDeviceBind(raw);
        if (deviceBinding != null) {
          return deviceBinding;
        }
      }
      if (expectedAction == 'square_account_action') {
        final squareAction = _decodeSquareAccountAction(raw);
        if (squareAction != null) {
          return squareAction;
        }
      }
      if (expectedAction == 'publish') {
        final publish = _decodePublishAuthorization(raw);
        if (publish != null) {
          return publish;
        }
      }
      if (expectedAction == 'citizenserve_cloudflare_publish') {
        final publish = _decodePublishAuthorization(
          raw,
          citizenserveCloudflare: true,
        );
        if (publish != null) {
          return publish;
        }
      }
      if (expectedAction == 'node_deploy') {
        final deployment = _decodeNodeDeployAuthorization(raw);
        if (deployment != null) {
          return deployment;
        }
      }
      if (raw.length == _roleAccessPayloadLen &&
          _hasPrefix(raw, _roleAccessPrefix)) {
        return _decodeRoleAccess(raw);
      }
      // CLEARING_DECRYPT challenge = prefix(4) + cid_number(32) + signer_public_key(32)
      //   + timestamp(8) + nonce(16)，长度由 primitives 单源常量锁定。 / + timestamp(8) + nonce(16), the length is pinned by the primitives single-source constant.
      if (raw.length == _clearingDecryptPayloadLen &&
          _hasPrefix(raw, _clearingDecryptPrefix)) {
        return _decodeClearingDecrypt(raw);
      }
      final citizenIdentity = _decodeCitizenIdentityPayload(raw);
      if (citizenIdentity != null) {
        return citizenIdentity;
      }
    } catch (_) {
      // 非 challenge payload，继续正常解码。 / Non-da challenge payload, continue to decode normally.
    }

    // 防误签由 strict 两色模式独家把关: / Anti-mistake signature is exclusively checked by strict two-color mode:
    // - decoder 解析失败(任何分支不匹配返回 null) → Reject → 禁止签名 / - decoder parsing failure (any branch mismatch returns null) → Reject → Prohibit signature
    // - 解析成功但 QR 动作码与 decoded.action 不一致 → Reject → 禁止签名 / - Parsing successful but the QR action code is inconsistent with decoded.action → Reject → Prohibit signature
    // 不按 spec_version 锁布局,合法新 spec 可直接解码,布局变了 strict 模式自动拦截。 / Without locking the layout according to spec_version, the legal new spec can be directly decoded, and the layout changes to strict mode and automatically intercepts.
    try {
      final bytes = _hexToBytes(payloadHex);
      if (bytes.length < 2) {
        return null;
      }

      final palletIndex = bytes[0];
      final callIndex = bytes[1];

      // 动作坐标直接复用生成注册表，避免再手写27号映射。 / The action coordinates are directly reused to generate the registry to avoid handwriting the No. 27 mapping.
      final registeredAction = GeneratedQrActionRegistry.actionKeyForCode(
        (palletIndex << 8) | callIndex,
      );
      if (const {
        'batch',
        'batch_all',
        'force_batch',
      }.contains(registeredAction)) {
        return _decodeUtility(bytes, registeredAction!);
      }

      // 坐标只来自公共注册表；新动作不增加协议字段或链状态读取。 / Coordinates come only from the registry; these actions add no protocol fields or chain-state reads.
      if (registeredAction == 'crosschain_send' ||
          registeredAction == 'transfer_foreign') {
        return _decodeNationalTransfer(bytes, registeredAction!);
      }
      if (registeredAction == 'swap_exact_in' ||
          registeredAction == 'swap_exact_out') {
        return _decodeNationalSwap(bytes, registeredAction!);
      }

      // 链上交易模块的带备注转账调用。 / Onchain / transfer_with_remark
      if (palletIndex == PalletRegistry.onchainPallet &&
          callIndex == PalletRegistry.transferWithRemarkCall) {
        return _decodeTransferWithRemark(bytes);
      }

      // ── InternalVote sub-pallet (20) · 内部投票管理员一人一票 ── / ── InternalVote sub-pallet (20) · One vote per person for the internal voting administrator ──
      if (palletIndex == PalletRegistry.internalVotePallet &&
          callIndex == PalletRegistry.internalVoteCall) {
        return _decodeInternalVote(bytes);
      }

      // ── JointVote sub-pallet (21) · 联合投票(内部投票阶段 + 联合公投)── / —— JointVote sub-pallet (21) · Joint voting (internal voting stage + joint referendum)──
      if (palletIndex == PalletRegistry.jointVotePallet) {
        if (callIndex == PalletRegistry.jointVoteCall) {
          return _decodeJointVote(bytes);
        }
        if (callIndex == PalletRegistry.castReferendumCall) {
          return _decodeCastReferendum(bytes);
        }
      }

      // ── ElectionVote sub-pallet (22) · 公民普选/机构岗位互选 ── / ── ElectionVote sub-pallet (22) · Citizens' universal susurage/Institutional Post Mutual Election ──
      if (palletIndex == PalletRegistry.electionVotePallet) {
        if (callIndex == PalletRegistry.castPopularVoteCall) {
          return _decodeCastPopularVote(bytes);
        }
        if (callIndex == PalletRegistry.castMutualVoteCall) {
          return _decodeCastMutualVote(bytes);
        }
      }

      // ── VotingEngine(9) · 引擎核心生命周期 extrinsic ── / ── VotingEngine(9) · Engine core lifecycle extrinsic ──
      // 仅承载 finalize_proposal / retry_passed_proposal / cancel_passed_proposal。 / Only carry finalize_proposal / retry_passed_proposal / cancel_passed_proposal.
      if (palletIndex == PalletRegistry.votingEnginePallet) {
        if (callIndex == PalletRegistry.finalizeProposalCall) {
          return _decodeFinalizeProposal(bytes);
        }
        if (callIndex == PalletRegistry.retryPassedProposalCall) {
          return _decodeProposalIdOnly(
            bytes,
            action: 'retry_passed_proposal',
            summaryTemplate: '手动触发已通过提案 #{id} 执行',
          );
        }
        if (callIndex == PalletRegistry.cancelPassedProposalCall) {
          return _decodeCancelPassedProposal(bytes);
        }
      }

      // ── Identity(10) · 公民链上投票/参选身份注册 + 注册局占号/吊销 ── / ── Identity(10) · Vote on CitizenChain/Elegidate Identity Registration + Registry Account/Revocation ──
      if (palletIndex == PalletRegistry.identityPallet) {
        if (callIndex == PalletRegistry.selfOccupyCidCall || callIndex == 11) {
          return _decodeBindCall(bytes, existing: callIndex == 11);
        }
        if (callIndex == PalletRegistry.selfRebindCidAccountIdCall || callIndex == 10) {
          return _decodeSelfRebindCidAccountId(bytes, dual: callIndex == 10);
        }
        if (callIndex == PalletRegistry.registerVotingIdentityCall) {
          return _decodeRegisterVotingIdentity(bytes);
        }
        if (callIndex == PalletRegistry.upgradeToCandidateIdentityCall) {
          return _decodeUpgradeToCandidateIdentity(bytes);
        }
        if (callIndex == PalletRegistry.updateVotingIdentityCall) {
          return _decodeUpdateVotingIdentity(bytes);
        }
        if (callIndex == PalletRegistry.updateCandidateIdentityCall) {
          return _decodeUpdateCandidateIdentity(bytes);
        }
        if (callIndex == PalletRegistry.revokeIdentityCall) {
          return _decodeRevokeIdentity(bytes);
        }
        if (callIndex == PalletRegistry.occupyCidCall) {
          return _decodeOccupyCid(bytes);
        }
        if (callIndex == PalletRegistry.adminRebindCidAccountIdCall) {
          return _decodeAdminRebindCidAccountId(bytes);
        }
        if (callIndex == PalletRegistry.revokeCidCall) {
          return _decodeRevokeCid(bytes);
        }
      }

      // ── Multisig(17) ──
      // 投票入口统一到 InternalVote::cast(20.0), / The voting entrance is unified to InternalVote::cast(20.0),
      // 手动重试入口统一到 VotingEngine::retry_passed_proposal(9.4), / Manually retry the entrance to VotingEngine::retry_passed_proposal(9.4),
      // 本 pallet 仅保留 3 条 propose_X。 / This pallet only retains 3 propose_X.
      if (palletIndex == PalletRegistry.multisigPallet) {
        if (callIndex == PalletRegistry.proposeTransferCall) {
          return _decodeProposeTransfer(bytes);
        }
        if (callIndex == PalletRegistry.proposeSafetyFundCall) {
          return _decodeProposeSafetyFund(bytes);
        }
        if (callIndex == PalletRegistry.proposeSweepCall) {
          return _decodeProposeSweep(bytes);
        }
      }

      // ── 协议升级 Upgrade(12) ── / ── Protocol Upgrade(12) ──
      // 路由分支删除:propose_runtime_upgrade / developer_direct_upgrade 的 / Route branch deletion: propose_runtime_upgrade / developer_direct_upgrade's
      // call_data 含完整 WASM(600KB+),物理上塞不进 QR。server 在 QR 里只放 / call_data contains complete WASM (600KB+), which cannot be physically stuffed into QR. Server is only put in QR
      // blake2_256(payload) = 32 字节哈希,decoder 拿不到 call_data,无法 / blake2_256(payload) = 32 byte hash, decoder can't get call_data, can't
      // SCALE 解析。改走 OfflineSignService.verifyPayload 的"哈希直签例外": / SCALE analysis. Change the "Hash Direct Signing Exception" of OfflineSignService.verifyPayload:
      // 用户在冷钱包屏幕上核对 32 字节哈希后放行。 / Users check the 32-byte hash on the cold wallet screen and release it.

      // ── PublicEntity(30) / PrivateEntity(31) ──
      // 公权机构与私权机构生命周期分别由两个 pallet 承载。 / The lifecycle of public power institutions and private power institutions is carried by two pallets respectively.
      if (palletIndex == PalletRegistry.publicEntityPallet ||
          palletIndex == PalletRegistry.privateEntityPallet) {
        final isPublic = palletIndex == PalletRegistry.publicEntityPallet;
        final entityLabel = isPublic ? _text("公权机构") : _text("私权机构");
        final closeAction = isPublic
            ? 'propose_close_public_institution'
            : 'propose_close_private_institution';
        if (callIndex == PalletRegistry.proposeCloseInstitutionCall) {
          // 机构 propose_close 携带注销凭证(nonce/签名/签发机构/签发管理员公钥), / Agency propose_close with cancellation certificate (nonce/signature/issuer/issuer public key),
          // 比个人多签多 3 个 Vec + 2×32,需专用解码;个人多签仍走 66 字节 _decodeProposeClose。 / 3 more Vec + 2×32 than individuals, which need special decoding; individuals still go 66 bytes _decodeProposeClose.
          return _decodeProposeCloseInstitution(
            bytes,
            action: closeAction,
            entityLabel: entityLabel,
          );
        }
        if (callIndex == PalletRegistry.updateInstitutionInfoCall) {
          return _decodeUpdateInstitutionInfo(
            bytes,
            action: isPublic
                ? 'update_public_institution_info'
                : 'update_private_institution_info',
            entityLabel: entityLabel,
          );
        }
        if (callIndex == PalletRegistry.addInstitutionAccountCall) {
          return _decodeAddInstitutionAccount(
            bytes,
            action: isPublic
                ? 'add_public_institution_account'
                : 'add_private_institution_account',
            entityLabel: entityLabel,
          );
        }
        if (callIndex == PalletRegistry.proposeInstitutionGovernanceCall) {
          return _decodeProposeInstitutionGovernance(
            bytes,
            action: isPublic
                ? 'propose_public_institution_governance'
                : 'propose_private_institution_governance',
            entityLabel: entityLabel,
            isPublic: isPublic,
          );
        }
        if (callIndex == PalletRegistry.proposeInstitutionPolicyCall) {
          final action = isPublic
              ? 'propose_public_institution_policy'
              : 'propose_private_institution_policy';
          if (expectedAction != null && expectedAction != action) {
            return null;
          }
          return _decodeInstitutionPolicy(
            bytes,
            action: action,
            entityLabel: entityLabel,
          );
        }
        if (callIndex == PalletRegistry.registerInstitutionRolesCall) {
          final registrationAction = isPublic
              ? 'register_public_institution_roles'
              : 'register_private_institution_roles';
          if (expectedAction != null && expectedAction != registrationAction) {
            return null;
          }
          return _decodeRegisterInstitutionRoles(
            bytes,
            action: registrationAction,
            entityLabel: entityLabel,
            isPublic: isPublic,
          );
        }
      }

      // ── Personal(7) ──
      // 个人多签生命周期 pallet,MODULE_TAG = b"per-mgmt"。 / Personal multi-sign lifecycle pallet,MODULE_TAG = b"per-mgmt".
      // ACTION enum 独立(ACTION_CREATE=0/ACTION_CLOSE=1),与实体生命周期模块互不干扰。 / ACTION enum is independent (ACTION_CREATE=0/ACTION_CLOSE=1), which does not interfere with the entity lifecycle module.
      if (palletIndex == PalletRegistry.personalPallet) {
        if (callIndex == PalletRegistry.proposeCreatePersonalCall) {
          return _decodeProposeCreatePersonal(bytes);
        }
        if (callIndex == PalletRegistry.proposeClosePersonalCall) {
          return _decodeProposeClose(
            bytes,
            action: 'propose_close_personal',
            summaryLabel: _text("个人多签"),
          );
        }
      }

      // ── Personal(7) ──
      // 个人成员变更归同一pallet，propose_admin_set_change(call_index=3)。 / Personal member changes belong to the same pallet, propose_admin_set_change(call_index=3).
      if (PalletRegistry.isPersonalAdminSetChangeCall(palletIndex, callIndex)) {
        return _decodeProposeAdminSetChange(bytes);
      }

      // ── ResolutionIssue(8) · 决议发行联合提案 ── / ── ResolutionIssue(8) · Resolution Issuance Joint Proposal ──
      // 全国人口快照随联合提案创建由投票引擎内联生成。 / The national population snapshot is generated by the voting engine inline with the joint proposal.
      if (palletIndex == PalletRegistry.resolutionIssuePallet) {
        if (callIndex == PalletRegistry.proposeIssuanceCall) {
          return _decodeProposeResolutionIssuance(bytes);
        }
      }

      // ── Destroy(13) ──
      // execute_destroy 走 VotingEngine::retry_passed_proposal。 / execute_destroy Go VotingEngine::retry_passed_proposal.
      if (palletIndex == PalletRegistry.destroyPallet) {
        if (callIndex == PalletRegistry.proposeDestroyCall) {
          return _decodeProposeDestroy(bytes);
        }
      }

      // ── GrandpaKey(15) ──
      // call 0 = 旧私钥不可用后的本机构内部投票恢复； / Call 0 = The internal voting of the institution is resumed after the old private key is not available;
      // call 1 = 单个委员发起、旧/新 GRANDPA 私钥共同签名的正常更换。 / Call 1 = normal replacement initiated by a single committee member and jointly signed by the old/new GRANDPA private key.
      if (palletIndex == PalletRegistry.grandpaKeyPallet) {
        if (callIndex ==
            PalletRegistry.proposeEmergencyGrandpaKeyRecoveryCall) {
          return _decodeGrandpaKeyChange(bytes, emergencyRecovery: true);
        }
        if (callIndex == PalletRegistry.scheduleGrandpaKeyRotationCall) {
          return _decodeGrandpaKeyChange(bytes, emergencyRecovery: false);
        }
      }

      // ── Offchain(19) · 清算行 L2 体系 ── / ── Offchain(19) · Clearing Bank L2 System ──
      if (palletIndex == PalletRegistry.offchainPallet) {
        if (callIndex == PalletRegistry.bindClearingBankCall) {
          return _decodeInstitutionCidCall(
            bytes,
            action: 'bind_clearing_bank',
            summaryPrefix: '绑定清算行',
            fieldKey: 'bank_cid_number',
          );
        }
        if (callIndex == PalletRegistry.depositCall) {
          return _decodeAmountOnlyCall(
            bytes,
            action: 'deposit_clearing_bank',
            summaryPrefix: '充值到清算行',
          );
        }
        if (callIndex == PalletRegistry.withdrawCall) {
          return _decodeAmountOnlyCall(
            bytes,
            action: 'withdraw_clearing_bank',
            summaryPrefix: '从清算行提现',
          );
        }
        if (callIndex == PalletRegistry.switchBankCall) {
          return _decodeInstitutionCidCall(
            bytes,
            action: 'switch_clearing_bank',
            summaryPrefix: '切换清算行',
            fieldKey: 'new_bank_cid_number',
          );
        }
        if (callIndex == PalletRegistry.registerClearingBankCall) {
          return _decodeRegisterClearingBank(bytes);
        }
        if (callIndex == PalletRegistry.updateClearingBankEndpointCall) {
          return _decodeUpdateClearingBankEndpoint(bytes);
        }
        if (callIndex == PalletRegistry.unregisterClearingBankCall) {
          return _decodeUnregisterClearingBank(bytes);
        }
        if (callIndex == PalletRegistry.proposeL2FeeRateCall) {
          return _decodeProposeL2FeeRate(bytes);
        }
      }

      // ── Address(33) · 注册局地址目录 ── / ── Address(33) · Directory of Address of the Registry ──
      if (palletIndex == PalletRegistry.addressPallet) {
        return _decodeAddressRegistryCall(bytes, callIndex);
      }

      // ── Square(34) · 广场发布、会员订阅与平台调价 ── / —— Square(34) · Square release, membership subscription and platform price adjustment ──
      if (palletIndex == PalletRegistry.squarePallet) {
        return switch (callIndex) {
          PalletRegistry.publishPostCall => _decodePublishPost(bytes),
          PalletRegistry.subscribeCall => _decodeSubscriptionChange(
            bytes,
            action: 'subscribe',
            actionText: '订阅',
          ),
          PalletRegistry.cancelSubscriptionCall => _decodeCancelSubscription(
            bytes,
          ),
          PalletRegistry.setCreatorPlansCall => _decodeSetCreatorPlans(bytes),
          PalletRegistry.changeSubscriptionPlanCall =>
            _decodeSubscriptionChange(
              bytes,
              action: 'change_subscription_plan',
              actionText: '更换订阅档位',
            ),
          PalletRegistry.proposeSetPlatformPriceCall =>
            _decodeProposeSetPlatformPrice(bytes),
          PalletRegistry.updateCreatorTierNameCall =>
            _decodeUpdateCreatorTierName(bytes),
          _ => null,
        };
      }

      // ── OnchainIssue(23) · 链上发行代币(Plain FT) ── / ── OnchainIssue(23) · Plain FT ──
      if (palletIndex == PalletRegistry.onchainIssuePallet) {
        return switch (callIndex) {
          PalletRegistry.proposeIssueCall => _decodeProposeAssetIssue(bytes),
          PalletRegistry.proposeMintCall => _decodeProposeAssetMint(bytes),
          PalletRegistry.proposeBurnCall => _decodeProposeAssetBurn(bytes),
          PalletRegistry.proposeCloseAssetCall => _decodeProposeAssetClose(
            bytes,
          ),
          PalletRegistry.proposeAssetTransferCall =>
            _decodeProposeAssetTransfer(bytes),
          PalletRegistry.proposeMonitorFreezeCall =>
            _decodeProposeMonitorFreeze(bytes, unfreeze: false),
          PalletRegistry.proposeMonitorUnfreezeCall =>
            _decodeProposeMonitorFreeze(bytes, unfreeze: true),
          PalletRegistry.proposeMonitorConfiscateCall =>
            _decodeProposeMonitorConfiscate(bytes),
          PalletRegistry.proposeMonitorForceTransferCall =>
            _decodeProposeMonitorForceTransfer(bytes),
          PalletRegistry.proposeMonitorForceCloseCall =>
            _decodeProposeMonitorForceClose(bytes),
          _ => null,
        };
      }

      // ── Legislation(25) · 立法/修法/废法发起 ── / ── Legislation(25) · Initiation of legislation/law revision/law abolition ──
      // 发起类 QR 由节点端生成(法律全文 SCALE 入 payload),冷钱包逐字段解码核对。 / The initiating class QR is generated by the node (legal full text SCALE into payload), and the cold wallet is decoded and checked field by field.
      if (palletIndex == PalletRegistry.legislationPallet) {
        if (callIndex == PalletRegistry.proposeEnactLawCall) {
          return _decodeProposeEnactLaw(bytes);
        }
        if (callIndex == PalletRegistry.proposeAmendLawCall) {
          return _decodeProposeAmendLaw(bytes);
        }
        if (callIndex == PalletRegistry.proposeRepealLawCall) {
          return _decodeProposeRepealLaw(bytes);
        }
      }

      // ── LegislationVote(26) · 立法专属投票引擎 ── / —— LegislationVote(26) · Legislative Exclusive Voting Engine ──
      // 代表机构表决/公投/行政签署/三人会签/护宪终审走 proposal_id+approve； / Representative body vote/referendum/administrative signature/three-person signature/constitutional protection final judgment proposal_id+approve;
      // 特别案人口作用域由投票引擎按 actor CID 推导。 / The population scope of the special case is derived by the voting engine according to the actor CID.
      if (palletIndex == PalletRegistry.legislationVotePallet) {
        if (callIndex == PalletRegistry.castRepresentativeVoteCall) {
          return _decodeCastRepresentativeVote(bytes);
        }
        if (callIndex == PalletRegistry.castLegislationReferendumCall) {
          return _decodeCastLegislationReferendum(bytes);
        }
        if (callIndex == PalletRegistry.executiveSignCall) {
          return _decodeProposalApprove(
            bytes,
            action: 'executive_sign',
            summaryTemplate: '行政签署 立法提案 #{id}：{vote}',
          );
        }
        if (callIndex == PalletRegistry.overrideSignCall) {
          return _decodeProposalApprove(
            bytes,
            action: 'override_sign',
            summaryTemplate: '三人会签 立法提案 #{id}：{vote}',
          );
        }
        if (callIndex == PalletRegistry.guardVoteCall) {
          return _decodeProposalApprove(
            bytes,
            action: 'guard_vote',
            summaryTemplate: '护宪终审 立法提案 #{id}：{vote}',
          );
        }
      }

      return null;
    } catch (_) {
      return null;
    }
  }

  /// 消费CitizenServe公开13行授权合同。离线信任快照随产品交付，不联网取配置。 / Consumer CitizenServe discloses 13 authorized contracts. Offline trust snapshots are delivered with the product, and the configuration is not networked.
  static DecodedPayload? _decodeTopup(Uint8List raw) {
    const keys = [
      'service_origin',
      'chain_genesis_hash',
      'account_id',
      'package_id',
      'token',
      'network',
      'asset',
      'recv_address',
      'pay_amount',
      'coin_fen',
      'config_hash',
      'recovery_hash',
    ];
    if (raw.length > 4096) {
      return null;
    }
    final lines = utf8.decode(raw).split('\n');
    if (lines.length != 14 ||
        lines.first != 'CitizenServe Topup' ||
        lines.last.isNotEmpty) {
      return null;
    }
    final values = <String, String>{};
    for (var i = 0; i < keys.length; i++) {
      final prefix = '${keys[i]}=', line = lines[i + 1];
      if (!line.startsWith(prefix)) {
        return null;
      }
      final value = line.substring(prefix.length);
      if (value.isEmpty || value.contains('\r')) {
        return null;
      }
      values[keys[i]] = value;
    }
    if (values['service_origin'] != 'https://www.crcfrcn.com' ||
        !ReviewContext.isGenesisHash(values['chain_genesis_hash']) ||
        !RegExp(r'^0x[0-9a-f]{64}$').hasMatch(values['account_id']!) ||
        !RegExp(r'^[0-9a-f]{64}$').hasMatch(values['recovery_hash']!)) {
      return null;
    }
    // 公开付款配置快照来源为CitizenServe /api/topup/config；不能把任意合约标成稳定币。 / The source of the public payment configuration snapshot is CitizenServe /api/topup/config; any contract cannot be marked as stable currency.
    const rails = [
      [
        'USDC',
        'ethereum',
        '0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48',
        '6',
        '0x5ce9b56b9d1812a7cf29841e21756f09ca7d223b',
      ],
      [
        'USDC',
        'base',
        '0x833589fcd6edb6e08f4c7c32d4f71b54bda02913',
        '6',
        '0x5ce9b56b9d1812a7cf29841e21756f09ca7d223b',
      ],
      [
        'USDC',
        'bnb',
        '0x8ac76a51cc950d9822d68b83fe1ad97b32cd580d',
        '18',
        '0x5ce9b56b9d1812a7cf29841e21756f09ca7d223b',
      ],
      [
        'USDT',
        'ethereum',
        '0xdac17f958d2ee523a2206206994597c13d831ec7',
        '6',
        '0x5ce9b56b9d1812a7cf29841e21756f09ca7d223b',
      ],
      [
        'USDT',
        'base',
        '0xfde4c96c8593536e31f229ea8f37b2ada2699bb2',
        '6',
        '0x5ce9b56b9d1812a7cf29841e21756f09ca7d223b',
      ],
      [
        'USDT',
        'bnb',
        '0x55d398326f99059ff775485246999027b3197955',
        '18',
        '0x5ce9b56b9d1812a7cf29841e21756f09ca7d223b',
      ],
    ];
    final catalog = [
      'CitizenServe Topup Config',
      'service_origin=${values['service_origin']}',
      'chain_genesis_hash=${values['chain_genesis_hash']}',
      'min_coin_fen=100000',
      'step_coin_fen=100000',
      'coin_per_usd=1000',
    ];
    List<String>? selected;
    for (final rail in rails) {
      catalog.add('rail=${rail.join('|')}');
      if (rail[0] == values['token'] && rail[1] == values['network']) {
        selected = rail;
      }
    }
    if (selected == null ||
        selected[2] != values['asset'] ||
        selected[4] != values['recv_address'] ||
        values['config_hash'] !=
            sha256.convert(utf8.encode('${catalog.join('\n')}\n')).toString()) {
      return null;
    }
    final id = values['package_id']!;
    if (!RegExp(r'^pkg_[1-9][0-9]{0,14}$').hasMatch(id)) {
      return null;
    }
    final amount = BigInt.parse(id.substring(4));
    final coin = amount * BigInt.from(100000);
    if (coin > BigInt.parse('18446744073709551615') ||
        values['pay_amount'] !=
            (amount * BigInt.from(10).pow(int.parse(selected[3]))).toString() ||
        values['coin_fen'] != coin.toString()) {
      return null;
    }
    final review = {
      ...values,
      'pay_amount': '$amount ${values['token']}',
      'coin_fen': _text("{arg0}.00 公民币", [
        (coin ~/ BigInt.from(100)).toString(),
      ]),
    };
    return DecodedPayload(
      action: 'topup',
      summary: _text("支付 {arg0} {arg1}，充值到指定公民账户", [
        (amount).toString(),
        (values['token']).toString(),
      ]),
      fields: values,
      reviewFields: review,
    );
  }

  /// 解码 CitizenApp 本机默认账户切换授权。 / Decode CitizenApp native default account switching authorization.
  ///
  /// SCALE 固定为 `genesis_hash(32) || current_default_account_id(32)` / SCALE is fixed as `genesis_hash(32) || current_default_account_id(32)`
  /// `|| Vec<AccountId> || expires_at(u64 LE) || nonce(16)`。完整目标顺序必须无重复， / `|| Vec<AccountId> || expires_at(u64 LE) || nonce(16)`. The complete order of the target must not be repeated,
  /// 第一项必须不同于原默认账户；载荷不允许出现 CID 或绑定版本字段。 / The first item must be different from the original default account; the load does not allow CID or binding version fields.
  static DecodedPayload? _decodeSwitchDefaultAccount(Uint8List bytes) {
    const fixedPrefixLength = 64;
    const trailerLength = 24;
    if (bytes.length < fixedPrefixLength + 1 + 32 + trailerLength) {
      return null;
    }
    final compact = _decodeCompactU32(bytes, fixedPrefixLength);
    final accountCount = compact.$1;
    final compactLength = compact.$2;
    if (compactLength == 0 || accountCount < 1 || accountCount > 256) {
      return null;
    }
    var offset = fixedPrefixLength + compactLength;
    final accountsEnd = offset + accountCount * 32;
    if (accountsEnd + trailerLength != bytes.length) {
      return null;
    }

    final currentDefaultAccountId = _bytesToLowerHex(bytes.sublist(32, 64));
    final orderedAccountIds = <String>[];
    final seen = <String>{};
    for (var index = 0; index < accountCount; index++) {
      final accountId = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
      offset += 32;
      if (!seen.add(accountId)) {
        return null;
      }
      orderedAccountIds.add(accountId);
    }
    if (orderedAccountIds.first == currentDefaultAccountId) {
      return null;
    }

    final expiresAt = _readU64Le(bytes, accountsEnd);
    if (expiresAt <= 0) {
      return null;
    }
    // 末尾 nonce 必须恰好 16 字节且已经由上面的总长度校验覆盖；它只防重放， / The last nonce must be exactly 16 bytes and has been covered by the total length check above; it only prevents playback,
    // 不在确认页展示原始值。 / The original value is not displayed on the confirmation page.
    final fields = <String, String>{
      'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
      'current_default_account_id': currentDefaultAccountId,
      'new_default_account_id': orderedAccountIds.first,
      'account_count': accountCount.toString(),
      'expires_at': expiresAt.toString(),
    };
    return DecodedPayload(
      action: 'switch_default_account',
      summary: _text("把设备默认账户切换为 {arg0}", [
        (orderedAccountIds.first).toString(),
      ]),
      fields: fields,
      reviewFields: fields,
    );
  }

  /// 解码同一MLS公钥登记；当前CID绑定账户授权，签名域固定0x1C。 / Decode the same MLS public key registration; the current CID binding account authorization, and the signature domain is fixed 0x1C.
  /// SCALE顺序：cid_number、binding_revision、account_id、public_key、issued_at。 / SCALE order: cid_number, binding_revision, account_id, public_key, issued_at.
  static DecodedPayload? _decodeMlsDeviceBind(Uint8List bytes) {
    var offset = 0;
    final cid = _readCidNumber(bytes, offset);
    if (cid == null) {
      return null;
    }
    offset = cid.$2;
    if (offset + 8 > bytes.length) {
      return null;
    }
    final bindingRevision = _readU64Le(bytes, offset);
    offset += 8;
    if (bindingRevision <= 0) {
      return null;
    }

    final account = _readStrictBoundedUtf8(bytes, offset, maxLength: 66);
    if (account == null || !RegExp(r'^0x[0-9a-f]{64}$').hasMatch(account.$1)) {
      return null;
    }
    offset = account.$2;
    final publicKey = _readStrictBoundedUtf8(bytes, offset, maxLength: 66);
    if (publicKey == null ||
        !RegExp(r'^0x[0-9a-f]{64}$').hasMatch(publicKey.$1)) {
      return null;
    }
    offset = publicKey.$2;
    if (offset + 8 != bytes.length) {
      return null;
    }
    final issuedAt = _readU64Le(bytes, offset);
    if (issuedAt <= 0) {
      return null;
    }

    final fields = <String, String>{
      'cid_number': cid.$1,
      'binding_revision': bindingRevision.toString(),
      'account_id': account.$1,
      'public_key': publicKey.$1,
      'issued_at': issuedAt.toString(),
    };
    return DecodedPayload(
      action: 'mls_device_bind',
      summary: _text("登记 {arg0} 的本机MLS公钥", [(cid.$1).toString()]),
      fields: fields,
      reviewFields: fields,
    );
  }

  /// 解码广场账户敏感动作载荷；布局与 Worker、CitizenApp 完全一致： / Decode the sensitive action load of the square account; the layout is completely consistent with Worker and CitizenApp:
  /// action + account_id + challenge_id + [membership_level] + expires_at。
  static DecodedPayload? _decodeSquareAccountAction(Uint8List bytes) {
    var offset = 0;
    final action = _readStrictBoundedUtf8(bytes, offset, maxLength: 64);
    if (action == null) {
      return null;
    }
    offset = action.$2;
    final actionLabel = switch (action.$1) {
      'subscribe_membership' => '订阅会员',
      'cancel_membership' => '取消订阅',
      'delete_account' => '注销用户',
      _ => null,
    };
    if (actionLabel == null) {
      return null;
    }

    final account = _readStrictBoundedUtf8(bytes, offset, maxLength: 66);
    if (account == null || !RegExp(r'^0x[0-9a-f]{64}$').hasMatch(account.$1)) {
      return null;
    }
    offset = account.$2;
    final challenge = _readStrictBoundedUtf8(bytes, offset, maxLength: 128);
    if (challenge == null || challenge.$1.isEmpty) {
      return null;
    }
    offset = challenge.$2;

    String? membershipLevel;
    if (action.$1 == 'subscribe_membership') {
      final level = _readStrictBoundedUtf8(bytes, offset, maxLength: 64);
      if (level == null || level.$1.isEmpty) {
        return null;
      }
      membershipLevel = level.$1;
      offset = level.$2;
    }
    if (offset + 8 != bytes.length) {
      return null;
    }
    final expiresAt = _readU64Le(bytes, offset);
    if (expiresAt <= 0) {
      return null;
    }

    final fields = <String, String>{
      'action_type': action.$1,
      'account_id': account.$1,
      'challenge_id': challenge.$1,
      'membership_level': ?membershipLevel,
      'expires_at': expiresAt.toString(),
    };
    return DecodedPayload(
      action: 'square_account_action',
      summary: _text("{arg0}（账户 {arg1}）", [
        (actionLabel).toString(),
        (account.$1).toString(),
      ]),
      fields: fields,
      reviewFields: <String, String>{...fields, 'action_type': actionLabel},
    );
  }

  static DecodedPayload? _decodeOnchinaConfirmAction(Uint8List raw) {
    try {
      final text = utf8.decode(raw);
      final value = jsonDecode(text);
      if (value is! Map<String, dynamic> ||
          value.length != 12 ||
          jsonEncode(value) != text ||
          value['domain'] != _onchinaConfirmActionDomain ||
          value['qr_proto'] != 'QR_V1') {
        return null;
      }
      final actionType = value['action_type'];
      final actorCid = value['actor_cid_number'];
      final province = value['actor_province_name'];
      final accountId = value['account_id'];
      final target = value['target'];
      final beforeHash = value['before_hash'];
      final afterHash = value['after_hash'];
      final actionId = value['action_id'];
      final requestHash = value['request_hash'];
      final expiresAt = value['expires_at'];
      if (actionType is! String ||
          actionType.isEmpty ||
          const {
            'CREATE_ADMIN',
            'UPDATE_ADMIN',
            'DELETE_ADMIN',
          }.contains(actionType) ||
          actorCid is! String ||
          !_isStructuredInstitutionCid(actorCid) ||
          province is! String ||
          accountId is! String ||
          !_isCanonicalHex32(accountId) ||
          target is! String ||
          beforeHash is! String ||
          afterHash is! String ||
          actionId is! String ||
          actionId.isEmpty ||
          requestHash is! String ||
          expiresAt is! int ||
          expiresAt <= 0) {
        return null;
      }
      final fields = <String, String>{
        'action_type': _onchinaConfirmActionLabel(actionType),
        'actor_cid_number': actorCid,
        'actor_province_name': province,
        'account_id': accountId,
        'target': target,
        'before_hash': beforeHash,
        'after_hash': afterHash,
        'action_id': actionId,
        'request_hash': requestHash,
        'expires_at': expiresAt.toString(),
      };
      return DecodedPayload(
        action: 'onchina_confirm',
        summary: _text("链上中国操作确认"),
        fields: fields,
        reviewFields: {
          'action_type': fields['action_type']!,
          'actor_cid_number': actorCid,
          'actor_province_name': province,
          'account_id': accountId,
          'target': target,
        },
      );
    } on Object {
      return null;
    }
  }

  static String _onchinaConfirmActionLabel(String actionType) {
    switch (actionType) {
      case 'PASSKEY_REGISTER':
        return '更新 Passkey';
      case 'INSTITUTION_CREATE':
        return '创建机构';
      case 'INSTITUTION_UPDATE':
        return '更新机构';
      case 'INSTITUTION_CREATE_ACCOUNT':
        return '新增机构账户';
      case 'INSTITUTION_DELETE_ACCOUNT':
        return '删除机构账户';
      case 'INSTITUTION_UPLOAD_DOCUMENT':
        return '上传机构文档';
      case 'INSTITUTION_DELETE_DOCUMENT':
        return '删除机构文档';
      case 'CITIZEN_BIND_COMMIT':
        return '确认电子护照绑定';
      default:
        return actionType;
    }
  }

  // 新28／29号调用只解释签入字段；资料不足不猜币种、精度或费用。 / New index-28/29 calls explain signed fields without guessing missing assets, precision, or fees.
  static String _registeredChain(String genesis) {
    final network = _context.networkByGenesis(genesis);
    return network == null
        ? _text("未匹配本地登记：{arg0}", [(genesis).toString()])
        : _text("{arg0}（{arg1}，本地登记）", [
            (network.name).toString(),
            (network.countryCode).toString(),
          ]);
  }

  static String _nationalAmount(BigInt amount, String issuer) {
    final network = _context.networkByGenesis(issuer);
    final decimals = network?.tokenDecimals;
    final symbol = network?.tokenSymbol;
    if (decimals == null ||
        decimals < 0 ||
        decimals > 18 ||
        symbol == null ||
        symbol.isEmpty) {
      return _text("{arg0} 最小单位（精度未确定）", [(amount).toString()]);
    }
    return _text("{arg0} {arg1}（{arg2} 最小单位，按本地登记精度{arg3}位）", [
      (_formatRawAssetAmount(amount, decimals)).toString(),
      (symbol).toString(),
      (amount).toString(),
      (decimals).toString(),
    ]);
  }

  static String _nativeAsset(String genesis) {
    final network = _context.networkByGenesis(genesis);
    return network?.tokenSymbol == null
        ? _text("执行链本币（创世哈希：{arg0}）", [(genesis).toString()])
        : _text("{arg0} · {arg1}（本地登记）", [
            (network!.tokenSymbol).toString(),
            (network.countryCode).toString(),
          ]);
  }

  static String _millisecondExpiry(BigInt value) {
    if (value <= BigInt.from(8640000000000000)) {
      return _text("{arg0}（Unix毫秒：{arg1}）", [
        (DateTime.fromMillisecondsSinceEpoch(
          value.toInt(),
          isUtc: true,
        ).toIso8601String()).toString(),
        (value).toString(),
      ]);
    }
    return _text("{arg0}（Unix毫秒，超出日期显示范围）", [(value).toString()]);
  }

  static DecodedPayload? _decodeNationalTransfer(
    Uint8List bytes,
    String action,
  ) {
    var offset = 2;
    String? destination;
    if (action == 'crosschain_send') {
      if (offset + 32 > bytes.length) {
        return null;
      }
      destination = _bytesToLowerHex(
        Uint8List.sublistView(bytes, offset, offset + 32),
      );
      offset += 32;
      if (!ReviewContext.isGenesisHash(destination)) {
        return null;
      }
    }
    if (offset + 32 + 32 + 16 > bytes.length) {
      return null;
    }
    final issuer = _bytesToLowerHex(
      Uint8List.sublistView(bytes, offset, offset + 32),
    );
    offset += 32;
    final recipient = Uint8List.sublistView(bytes, offset, offset + 32);
    offset += 32;
    final amount = _readU128Le(bytes, offset);
    offset += 16;
    if (!ReviewContext.isGenesisHash(issuer) || amount <= BigInt.zero) {
      return null;
    }
    BigInt? expiry;
    if (action == 'crosschain_send') {
      if (offset + 8 > bytes.length) {
        return null;
      }
      var milliseconds = BigInt.zero;
      for (var i = 0; i < 8; i++) {
        milliseconds |= BigInt.from(bytes[offset + i]) << (8 * i);
      }
      expiry = milliseconds;
      offset += 8;
      if (milliseconds <= BigInt.zero) {
        return null;
      }
    }
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final context = readSigningPayloadContext(bytes)!;
    if (destination == context.genesisHash ||
        (action == 'transfer_foreign' && issuer == context.genesisHash)) {
      return null;
    }
    final fields = <String, String>{
      'execution_chain': _registeredChain(context.genesisHash),
      if (destination != null)
        'destination_chain': _registeredChain(destination),
      'asset_origin': issuer,
      'asset_description': issuer == context.genesisHash
          ? _nativeAsset(issuer)
          : _text("发行链：{arg0}", [(_registeredChain(issuer)).toString()]),
      'transfer_amount': _nationalAmount(amount, issuer),
      'recipient_account_id': _bytesToLowerHex(recipient),
      if (expiry != null) 'expires_at': _millisecondExpiry(expiry),
      'transfer_fee_notice': _reviewValue('transfer_fee_notice', const {}),
      'offline_scope': _reviewValue('offline_scope', const {}),
    };
    return DecodedPayload(
      action: action,
      summary: action == 'crosschain_send'
          ? _text("跨链转出资产")
          : _text("在本链转出外来资产"),
      fields: {
        ...fields,
        'amount_raw': amount.toString(),
        'destination_genesis_hash': ?destination,
      },
      reviewFields: fields,
    );
  }

  static DecodedPayload? _decodeNationalSwap(Uint8List bytes, String action) {
    // Vec两项必须使用标准Compact编码；Box不增加SCALE标签。 / A two-item Vec must use canonical Compact encoding; Box adds no SCALE tag.
    if (bytes.length < 3 || bytes[2] != 8) {
      return null;
    }
    var offset = 3;
    final assets = <int?>[];
    for (var index = 0; index < 2; index++) {
      if (offset >= bytes.length) {
        return null;
      }
      final tag = bytes[offset++];
      if (tag == 0) {
        assets.add(null);
      } else if (tag == 1) {
        if (offset + 4 > bytes.length) {
          return null;
        }
        assets.add(_readU32Le(bytes, offset));
        offset += 4;
      } else {
        return null;
      }
    }
    if ((assets[0] == null) == (assets[1] == null) ||
        offset + 16 + 16 + 32 + 1 > bytes.length) {
      return null;
    }
    final amount = _readU128Le(bytes, offset);
    offset += 16;
    final limit = _readU128Le(bytes, offset);
    offset += 16;
    final recipient = Uint8List.sublistView(bytes, offset, offset + 32);
    offset += 32;
    if (amount <= BigInt.zero ||
        limit <= BigInt.zero ||
        bytes[offset++] != 1 ||
        !_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final context = readSigningPayloadContext(bytes)!;
    String asset(int? id) => id == null
        ? _nativeAsset(context.genesisHash)
        : _text("本链外来资产编号{arg0}（币名和精度未确定）", [(id).toString()]);
    String quantity(BigInt raw, int? id) => id == null
        ? _nationalAmount(raw, context.genesisHash)
        : _text("{arg0} 最小单位（资产编号{arg1}，精度未确定）", [
            (raw).toString(),
            (id).toString(),
          ]);
    final input = action == 'swap_exact_in';
    final fields = <String, String>{
      'execution_chain': _registeredChain(context.genesisHash),
      'input_asset': asset(assets[0]),
      'output_asset': asset(assets[1]),
      if (input) 'amount_in': quantity(amount, assets[0]),
      if (input) 'amount_out_min': quantity(limit, assets[1]),
      if (!input) 'amount_out': quantity(amount, assets[1]),
      if (!input) 'amount_in_max': quantity(limit, assets[0]),
      'recipient_account_id': _bytesToLowerHex(recipient),
      'account_preservation': _reviewValue('account_preservation', const {}),
      'swap_fee_notice': _reviewValue('swap_fee_notice', const {}),
      'offline_scope': _reviewValue('offline_scope', const {}),
    };
    return DecodedPayload(
      action: action,
      summary: input
          ? _text("固定支付数量换币，低于最少到账则失败")
          : _text("固定到账数量换币，高于最大支付则失败"),
      fields: {
        ...fields,
        'amount_raw': amount.toString(),
        'limit_raw': limit.toString(),
      },
      reviewFields: fields,
    );
  }

  static BigInt _transferFee(BigInt amount, bool hasRemark) {
    final rounded = (amount + BigInt.from(500)) ~/ BigInt.from(1000);
    return (rounded < BigInt.from(10) ? BigInt.from(10) : rounded) +
        (hasRemark ? BigInt.from(100) : BigInt.zero);
  }

  // 完整解码每个普通转账子项，拒绝嵌套、未知调用、截断及非法UTF-8。 / Completely decode each ordinary transfer sub-item, rejecting nesting, unknown calls, truncation and illegal UTF-8.
  static DecodedPayload? _decodeUtility(Uint8List bytes, String action) {
    var offset = 2;
    final (count, size) = _decodeCompactU32(bytes, offset);
    if (size == 0 ||
        count == 0 ||
        size !=
            (count < 64
                ? 1
                : count < 16384
                ? 2
                : count < 1073741824
                ? 4
                : 5)) {
      return null;
    }
    offset += size;
    if (count > (bytes.length - offset) ~/ 51) {
      return null;
    }
    var total = BigInt.zero, fees = BigInt.zero;
    final max = (BigInt.one << 128) - BigInt.one;
    final lines = <String>[], accounts = <String>[];
    for (var i = 0; i < count; i++) {
      if (offset + 51 > bytes.length ||
          bytes[offset] != PalletRegistry.onchainPallet ||
          bytes[offset + 1] != PalletRegistry.transferWithRemarkCall) {
        return null;
      }
      offset += 2;
      final account = bytes.sublist(offset, offset + 32);
      offset += 32;
      final amount = _readU128Le(bytes, offset);
      offset += 16;
      if (amount <= BigInt.zero) {
        return null;
      }
      final (length, lengthSize) = _decodeCompactU32(bytes, offset);
      if (lengthSize == 0 ||
          length > 99 ||
          lengthSize != (length < 64 ? 1 : 2)) {
        return null;
      }
      offset += lengthSize;
      if (offset + length > bytes.length) {
        return null;
      }
      final remark = utf8.decode(
        bytes.sublist(offset, offset + length),
        allowMalformed: false,
      );
      offset += length;
      final fee = _transferFee(amount, length > 0);
      total += amount;
      fees += fee;
      if (total > max || fees > max || total + fees > max) {
        return null;
      }
      accounts.add(_bytesToLowerHex(account));
      final cc58 = _address(account.toList());
      lines.add(
        _text(
          "第{arg0}笔\n收款地址：{arg1}\n金额：{arg2} {arg3}\n备注：{arg4}\n成功时手续费：{arg5} {arg6}",
          [
            (i + 1).toString(),
            (cc58).toString(),
            (_fenToYuan(amount)).toString(),
            (_unit).toString(),
            (remark.isEmpty ? _text("无") : remark).toString(),
            (_fenToYuan(fee)).toString(),
            (_unit).toString(),
          ],
        ),
      );
    }
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final review = <String, String>{
      'transfers': lines.join('\n\n'),
      'transfer_count': count.toString(),
      'amount_yuan': '${_fenToYuan(total)} $_unit',
      'fee_yuan': _text("{arg0} {arg1}（全部成功）", [
        (_fenToYuan(fees)).toString(),
        (_unit).toString(),
      ]),
      'fee_policy': action == 'batch_all'
          ? _text("全部成功逐笔收费；任一笔失败，整批本金、手续费及分账回滚。")
          : action == 'force_batch'
          ? _text("各笔独立执行，失败不影响后续，仅成功项按原费率收费并逐笔分账。")
          : _text("遇错停止，仅此前成功项收费，失败及未执行项不收费。"),
    };
    return DecodedPayload(
      action: action,
      summary: _text("{arg0}笔转账，本金{arg1}{arg2}", [
        (count).toString(),
        (_fenToYuan(total)).toString(),
        (_unit).toString(),
      ]),
      fields: {...review, 'recipient_account_ids': jsonEncode(accounts)},
      reviewFields: review,
    );
  }

  // Onchain(4) / transfer_with_remark(0)
  // 格式：[0x04][0x00][beneficiary_account_id:AccountId32][amount:u128_le] / Format: [0x04][0x00][beneficiary_account_id:AccountId32][amount:u128_le]
  //      [remark:BoundedVec<u8>]
  static DecodedPayload? _decodeTransferWithRemark(Uint8List bytes) {
    // 2 (pallet+call) + 32 (AccountId) + 16 (u128) + 至少 1 (Vec len) / 2 (pallet+call) + 32 (AccountId) + 16 (u128) + at least 1 (Vec len)
    if (bytes.length < 51) {
      return null;
    }

    var offset = 2;

    // 收款地址 32 bytes / Receiving address 32 bytes
    final toAccountId = bytes.sublist(offset, offset + 32);
    offset += 32;
    final toAddress = _address(toAccountId.toList());

    // amount: u128 little-endian（分） / Amount: u128 little-endian (points)
    final amountFen = _readU128Le(bytes, offset);
    offset += 16;

    // 备注字段remark：有界字节向量BoundedVec<u8>。 / remark: BoundedVec<u8>
    final (remarkLen, remarkLenSize) = _decodeCompactU32(bytes, offset);
    if (remarkLenSize == 0 || remarkLen > 99 || amountFen <= BigInt.zero) {
      return null;
    }
    offset += remarkLenSize;
    if (offset + remarkLen > bytes.length) {
      return null;
    }
    if (!_hasValidSigningTail(bytes, offset + remarkLen)) {
      return null;
    }
    final remark = remarkLen == 0
        ? ''
        : utf8.decode(
            bytes.sublist(offset, offset + remarkLen),
            allowMalformed: false,
          );

    final amountYuan = _fenToYuan(amountFen);
    final remarkSuffix = remark.isEmpty
        ? ''
        : _text("，备注：{arg0}", [(remark).toString()]);

    return DecodedPayload(
      action: 'transfer',
      summary: _text("转账 {arg0} {arg1} 给 {arg2}{arg3}", [
        (amountYuan).toString(),
        (_unit).toString(),
        (_truncateAddress(toAddress)).toString(),
        (remarkSuffix).toString(),
      ]),
      fields: {
        'recipient_account_id': _bytesToLowerHex(toAccountId),
        'amount_yuan': '$amountYuan $_unit',
        'remark': remark,
        'fee_yuan':
            '${_fenToYuan(_transferFee(amountFen, remarkLen > 0))} $_unit',
        'fee_policy': _text("仅转账成功收费，失败本金、手续费及分账一起回滚。"),
      },
    );
  }

  // Multisig(17) / propose_transfer(0)
  // 格式：[0x11][0x00][actor_cid_number:Option<CidNumber>] / Format: [0x11][0x00][actor_cid_number:Option<CidNumber>]
  //      [proposer_role_code:Option<RoleCode>][funding_account_id:AccountId32]
  //      [beneficiary_account_id:AccountId32][amount:u128][remark:Vec]。
  // Some(CID) 是机构账户交易；None 是个人多签交易，禁止用账户反推机构身份。 / Some (CID) is an institutional account transaction; None is an individual multi-signing transaction, and it is forbidden to use the account to push back the institutional identity.
  static DecodedPayload? _decodeProposeTransfer(Uint8List bytes) {
    if (bytes.length < 2 + 1 + 32 + 32 + 16 + 1) {
      return null;
    }
    var offset = 2;
    final actorRead = _readOptionalCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    final actorCidNumber = actorRead.$1;
    offset = actorRead.$2;
    final roleRead = _readOptionalRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    final proposerRoleCode = roleRead.$1;
    offset = roleRead.$2;
    if ((actorCidNumber == null) != (proposerRoleCode == null)) {
      return null;
    }
    if (offset + 32 + 32 + 16 > bytes.length) {
      return null;
    }
    final fundingAccountBytes = bytes.sublist(offset, offset + 32);
    offset += 32;
    final fundingAccount = _bytesToLowerHex(
      Uint8List.fromList(fundingAccountBytes),
    );

    // beneficiary_account_id:32 bytes（无 MultiAddress 前缀） / beneficiary_account_id:32 bytes (no MultiAddress prefix)
    final beneficiaryId = bytes.sublist(offset, offset + 32);
    offset += 32;
    final beneficiary = _bytesToLowerHex(Uint8List.fromList(beneficiaryId));

    // amount: u128 little-endian（16 字节） / Amount: u128 little-endian (16 bytes)
    final amountFen = _readU128Le(bytes, offset);
    offset += 16;
    final amountYuan = _fenToYuan(amountFen);

    // 备注字段remark：字节向量Vec<u8>。 / remark: Vec<u8>
    final (remarkLen, remarkLenSize) = _decodeCompactU32(bytes, offset);
    if (remarkLenSize == 0) {
      return null;
    }
    offset += remarkLenSize;
    if (offset + remarkLen > bytes.length) {
      return null;
    }
    if (!_hasValidSigningTail(bytes, offset + remarkLen)) {
      return null;
    }
    var remark = '';
    if (remarkLen > 0) {
      remark = utf8.decode(
        bytes.sublist(offset, offset + remarkLen),
        allowMalformed: true,
      );
    }

    return DecodedPayload(
      action: 'propose_transfer',
      summary: _text("{arg0}提案转账 {arg1} {arg2} 给 {arg3}", [
        (actorCidNumber == null
                ? _text("个人多签")
                : _text("机构 {arg0}", [(actorCidNumber).toString()]))
            .toString(),
        (amountYuan).toString(),
        (_unit).toString(),
        (_truncateAddress(beneficiary)).toString(),
      ]),
      fields: <String, String>{
        'actor_cid_number': ?actorCidNumber,
        'proposer_role_code': ?proposerRoleCode,
        if (actorCidNumber != null) 'institution_account_id': fundingAccount,
        if (actorCidNumber == null) 'personal_account_id': fundingAccount,
        'operation_fee_payer_description': actorCidNumber == null
            ? _text("签名管理员钱包")
            : _reviewValue('operation_fee_payer_description', {
                'actor_cid_number': actorCidNumber,
              }),
        'execution_fee_payer_description': actorCidNumber == null
            ? fundingAccount
            : _reviewValue('execution_fee_payer_description', {
                'actor_cid_number': actorCidNumber,
              }),
        'beneficiary_account_id': beneficiary,
        'amount_yuan': '$amountYuan $_unit',
        'remark': remark,
      },
    );
  }

  // 业务 pallet 的 finalize_X / vote_X 全部下线, / The finalize_X / vote_X of the business pallet are all offline,
  // 冷钱包统一通过 `_decodeInternalVote` 解码一人一票的投票 payload。 / The cold wallet uniformly decodes the voting payload of one person and one vote through `_decodeInternalVote`.
  // InternalVote(20) / cast(0)
  // 格式：[0x14][0x00][proposal_id:u128_le][ticket_claim][approve:bool] / Format: [0x14][0x00][proposal_id:u128_le][ticket_claim][approve:bool]
  //
  // 统一入口：机构治理、个人多签、决议销毁、共识密钥及多签转账的 / Unified entrance: institutional governance, personal multi-signing, resolution destruction, consensus key and multi-signing transfer
  // 机构岗位选民/个人成员投票都走 InternalVote::cast(20.0)， / Institutional post voters/individual members vote on InternalVote::cast(20.0),
  // 冷钱包不按业务 pallet 分路解码投票 payload。 / Cold wallets do not decode and vote payload according to business pallet.
  static DecodedPayload? _decodeInternalVote(Uint8List bytes) {
    if (bytes.length < 20) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    var offset = 18;
    final claim = bytes[offset++];
    String? voterRoleCode;
    if (claim == 1) {
      final roleRead = _readRoleCode(bytes, offset);
      if (roleRead == null) {
        return null;
      }
      voterRoleCode = roleRead.$1;
      offset = roleRead.$2;
    } else if (claim != 0) {
      return null;
    }
    if (offset >= bytes.length) {
      return null;
    }
    final approveByte = bytes[offset++];
    if (approveByte > 1) {
      return null;
    }
    final approve = approveByte == 1;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final voteText = approve ? _text("赞成") : _text("反对");
    return DecodedPayload(
      action: 'internal_vote',
      summary: _text("内部投票 提案 #{arg0}：{arg1}", [
        (proposalId).toString(),
        (voteText).toString(),
      ]),
      fields: {
        'proposal_id': proposalId.toString(),
        'ticket_claim': claim == 0 ? 'personal' : 'institution_role',
        'voter_role_code': ?voterRoleCode,
        'approve': approve.toString(),
      },
    );
  }

  // VotingEngine(9) / finalize_proposal(3)
  // 格式：[0x09][0x03][proposal_id:u128_le] / Format: [0x09][0x03][proposal_id:u128_le]
  //
  // 任意账户触发终态执行,无需签投票语义。引擎核心 lifecycle extrinsic。 / Any account triggers the final execution without signing the voting semantics. Engine core lifecycle extrinsic.
  static DecodedPayload? _decodeFinalizeProposal(Uint8List bytes) {
    // call_data: 2 + 16 = 18
    if (bytes.length < 18 || !_hasValidSigningTail(bytes, 18)) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    return DecodedPayload(
      action: 'finalize_proposal',
      summary: _text("触发提案 #{arg0} 终态执行", [(proposalId).toString()]),
      fields: {'proposal_id': proposalId.toString()},
    );
  }

  // VotingEngine模块9的取消已通过提案调用，调用索引为5。 / VotingEngine(9) / cancel_passed_proposal(5)
  //
  // 链端签名(统一取消入口,引擎核心 extrinsic): / Chain signature (unified cancellation entrance, engine core extrinsic):
  //   pub fn cancel_passed_proposal(
  //     origin,
  //     proposal_id: u128,
  //     _reason: BoundedVec<u8, MaxProposalDataLen>,
  //   )
  //
  // SCALE布局：模块0x09、调用0x05、128位小端提案编号，以及Compact<u32>编码的原因长度和原因字节。 / SCALE: [0x09][0x05][proposal_id:u128_le][Compact<u32> reason_len + reason_bytes]
  static DecodedPayload? _decodeCancelPassedProposal(Uint8List bytes) {
    if (bytes.length < 19) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    var offset = 18;

    // _reason: BoundedVec<u8> — 空 reason 也带 1 字节 Compact(0) 前缀。 / _Reason: BoundedVec<u8> — Empty reason also has a 1-byte Compact(0) prefix.
    final (reasonLen, reasonLenSize) = _decodeCompactU32(bytes, offset);
    if (reasonLenSize == 0) {
      return null;
    }
    offset += reasonLenSize;
    if (offset + reasonLen > bytes.length) {
      return null;
    }
    var reason = '';
    if (reasonLen > 0) {
      reason = utf8.decode(
        bytes.sublist(offset, offset + reasonLen),
        allowMalformed: true,
      );
    }
    offset += reasonLen;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }

    return DecodedPayload(
      action: 'cancel_passed_proposal',
      summary: _text("取消已通过但不可执行的提案 #{arg0}", [(proposalId).toString()]),
      fields: {'proposal_id': proposalId.toString(), 'reason': reason},
    );
  }

  // JointVote(21) / cast_role_vote(0)
  // 格式：[0x15][0x00][proposal_id:u128_le][cid_number][voter_role_code][approve] / Format: [0x15][0x00][proposal_id:u128_le][cid_number][voter_role_code][approve]
  static DecodedPayload? _decodeJointVote(Uint8List bytes) {
    if (bytes.length < 20) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    final cidRead = _readCidNumber(bytes, 18);
    if (cidRead == null) {
      return null;
    }
    final cidNumber = cidRead.$1;
    final roleRead = _readRoleCode(bytes, cidRead.$2);
    if (roleRead == null || roleRead.$2 >= bytes.length) {
      return null;
    }
    final voterRoleCode = roleRead.$1;
    final approveByte = bytes[roleRead.$2];
    if (approveByte > 1) {
      return null;
    }
    final approve = approveByte == 1;
    final callEnd = roleRead.$2 + 1;
    if (!_hasValidSigningTail(bytes, callEnd)) {
      return null;
    }
    final voteText = approve ? _text("赞成") : _text("反对");

    return DecodedPayload(
      action: 'joint_vote',
      summary: _text("联合投票 {arg0} 对提案 #{arg1}：{arg2}", [
        (cidNumber).toString(),
        (proposalId).toString(),
        (voteText).toString(),
      ]),
      fields: {
        'proposal_id': proposalId.toString(),
        'cid_number': cidNumber,
        'voter_role_code': voterRoleCode,
        'approve': approve.toString(),
      },
    );
  }

  // JointVote(21) / cast_referendum(1)
  // 格式：[0x15][0x01][proposal_id:u128_le][approve:bool] / Format: [0x15][0x01][proposal_id:u128_le][approve:bool]
  static DecodedPayload? _decodeCastReferendum(Uint8List bytes) {
    if (bytes.length < 19 || !_hasValidSigningTail(bytes, 19)) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    final approveByte = bytes[18];
    if (approveByte > 1) {
      return null;
    }
    final approve = approveByte == 1;
    final voteText = approve ? _text("赞成") : _text("反对");

    return DecodedPayload(
      action: 'cast_referendum',
      summary: _text("公民投票 提案 #{arg0}：{arg1}", [
        (proposalId).toString(),
        (voteText).toString(),
      ]),
      fields: {
        'proposal_id': proposalId.toString(),
        'approve': approve.toString(),
      },
    );
  }

  // ElectionVote模块22的全民投票调用，调用索引为2。 SCALE布局：模块22、调用2、128位提案编号，以及由CID和账户组成的候选主体。
  // ElectionVote(22) / cast_popular_vote(2)
  // SCALE:[22][2][proposal_id:u128][candidate_subject(cid_number+account_id)]。
  static DecodedPayload? _decodeCastPopularVote(Uint8List bytes) {
    if (bytes.length < 51) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    final candidate = _readCitizenSubject(bytes, 18);
    if (candidate == null || !_hasValidSigningTail(bytes, candidate.$3)) {
      return null;
    }
    return DecodedPayload(
      action: 'cast_popular_vote',
      summary: _text("公民普选 提案 #{arg0}：投给 {arg1}", [
        (proposalId).toString(),
        (candidate.$1).toString(),
      ]),
      fields: {
        'proposal_id': proposalId.toString(),
        'cid_number': candidate.$1,
        'account_id': candidate.$2,
      },
    );
  }

  // ElectionVote模块22的相互投票调用，调用索引为3。 SCALE布局：模块22、调用3、128位提案编号、投票岗位码和候选主体。
  // ElectionVote(22) / cast_mutual_vote(3)
  // SCALE:[22][3][proposal_id:u128][voter_role_code][candidate_subject]。
  static DecodedPayload? _decodeCastMutualVote(Uint8List bytes) {
    if (bytes.length < 52) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    final role = _readRoleCode(bytes, 18);
    if (role == null) {
      return null;
    }
    final candidate = _readCitizenSubject(bytes, role.$2);
    if (candidate == null || !_hasValidSigningTail(bytes, candidate.$3)) {
      return null;
    }
    return DecodedPayload(
      action: 'cast_mutual_vote',
      summary: _text("机构岗位互选 提案 #{arg0}：{arg1} 席位投给 {arg2}", [
        (proposalId).toString(),
        (role.$1).toString(),
        (candidate.$1).toString(),
      ]),
      fields: {
        'proposal_id': proposalId.toString(),
        'voter_role_code': role.$1,
        'cid_number': candidate.$1,
        'account_id': candidate.$2,
      },
    );
  }

  /// 严格读取 `CitizenSubject { cid_number, account_id }`。 / Strictly read `CitizenSubject { cid_number, account_id }`.
  static (String, String, int)? _readCitizenSubject(
    Uint8List bytes,
    int offset,
  ) {
    final cid = _readCidNumber(bytes, offset);
    if (cid == null || cid.$2 + 32 > bytes.length) {
      return null;
    }
    final walletBytes = Uint8List.fromList(bytes.sublist(cid.$2, cid.$2 + 32));
    return (cid.$1, _bytesToLowerHex(walletBytes), cid.$2 + 32);
  }

  // 协议升级 Upgrade(12) / propose_runtime_upgrade(0) / developer_direct_upgrade(2) / Protocol Upgrade(12) / propose_runtime_upgrade(0) / developer_direct_upgrade(2)
  //
  // 无 SCALE decoder: / No SCALE decoder:
  //   - call_data 含完整 WASM(600KB+),物理上塞不进 QR / - call_data contains complete WASM (600KB+), physically cannot be stuffed into QR
  //   - server signing.rs 对这两个 action 在 QR 里只放 blake2_256(payload) / - server signing.rs only put blake2_256(payload) in QR for these two actions
  //     = 32 字节哈希,decoder 拿不到完整 call_data / = 32 byte hash, decoder can't get the complete call_data
  //   - wasm_bytes 不在 QR 里,故 decoder 无法复算 sha256(wasm_bytes) / - wasm_bytes is not in QR, so decoder cannot reproduce sha256(wasm_bytes)
  //
  // 走 OfflineSignService.verifyPayload 的"哈希直签例外": / Go to OfflineSignService.verifyPayload's "Hash Direct Signing Exception":
  //   - 收到 32 字节 payload + QR 动作码 ∈ {两个 wasm 升级 action} / - Receive 32-byte payload + QR action code ∈ {two wasm upgrade action}
  //   - 用户在冷钱包屏幕上核对桌面 app 显示的 WASM 哈希后放行, / - Users check the WASM hash displayed by the desktop app on the cold wallet screen and release it,
  //     签的就是这份 WASM 哈希。 / Signed is this WASM hash.
  // 本机岗位授权（非链上交易，二进制前缀域） / Local position authorization (non-on-chain transaction, binary prefix domain)
  // 格式：prefix(4B = GMB||0x18) + cid_number(32B,右补零) / Format: prefix(4B = GMB||0x18) + cid_number(32B, right fill in zero)
  //      + institution_code([u8;4]) + kind(u8) + signer_public_key(32B)
  //      + timestamp(8B, u64 LE) + nonce(16B) = 97B。
  // CID是机构唯一主键，签名账户仍按固定原字段读取。 / CID is the only primary key of the institution, and the signature account is still read according to the fixed original field.
  static DecodedPayload? _decodeRoleAccess(Uint8List bytes) {
    if (bytes.length != _roleAccessPayloadLen) {
      return null;
    }

    var offset = _roleAccessPrefix.length;
    final cidRead = _readFixedInstitutionCidSlot(bytes, offset);
    if (cidRead == null) {
      return null;
    }
    final cidNumber = cidRead.$1;
    offset = cidRead.$2;

    final codeBytes = bytes.sublist(offset, offset + 4);
    offset += 4;
    final code = InstitutionCode.codeToString(codeBytes);
    final kind = bytes[offset++];
    if (!_roleAccessKindMatchesCode(code, kind) ||
        !_cidContainsInstitutionCode(cidNumber, code)) {
      return null;
    }

    final signerPublicKey = bytes.sublist(offset, offset + 32);
    final institutionLabel = InstitutionCode.codeLabel(code);

    return DecodedPayload(
      action: 'role_access',
      summary: _text("授权{arg0}本机岗位访问", [(institutionLabel).toString()]),
      fields: {
        'cid_number': cidNumber,
        'institution_code': institutionLabel,
        'signer_public_key': _bytesToLowerHex(
          Uint8List.fromList(signerPublicKey),
        ),
      },
      reviewFields: {
        'cid_number': cidNumber,
        'institution_code': institutionLabel,
        'signer_public_key': _bytesToLowerHex(
          Uint8List.fromList(signerPublicKey),
        ),
      },
    );
  }

  /// 岗位权限载荷中的机构码必须与 CID 核心段一致。 / The institution code in the post authority payload must be consistent with the CID core segment.
  ///
  /// 这里只核对 CID 内嵌的 3/4 字符机构码，不复制链端校验和与盈利属性规则。 / Here, only the 3/4-character mechanism code embedded in CID is checked, and the chain-end checksum and profit attribute rules are not copied.
  static bool _cidContainsInstitutionCode(String cidNumber, String code) {
    final segments = cidNumber.split('-');
    return _isStructuredInstitutionCid(cidNumber) &&
        (code.length == 3 || code.length == 4) &&
        segments.length == 4 &&
        segments[1].startsWith(code);
  }

  /// 只镜像 CID 的固定分段/字符布局；完整校验和仍由链端唯一实现裁决。 / Only mirror the fixed segment/character layout of CID; the complete checksum is still ruled by the chain end.
  static bool _isStructuredInstitutionCid(String cidNumber) {
    if (!RegExp(
      r'^[A-Z0-9]{5}-[A-Z0-9]{5}-[0-9]{9}-[0-9]{4,10}$',
    ).hasMatch(cidNumber)) {
      return false;
    }
    final text = cidNumber.split('-').last;
    final year = int.tryParse(text);
    // 年份为 u32；至少四位补零，保留旧 CID，拒绝越界及新增的歧义前导零。 / The year is u32; at least four digits make up for zeros, keep the old CID, and refuse to cross the boundary and add ambiguous leading zeros.
    return year != null &&
        year <= 0xffffffff &&
        year.toString().padLeft(4, '0') == text;
  }

  // 清算解密授权（非链上交易，二进制前缀域）。 / Clearing decryption authorization (non-on-chain transactions, binary prefix domains).
  // 格式：prefix(4B = GMB||0x19) + cid_number(32B,右补零) / Format: prefix(4B = GMB||0x19) + cid_number(32B, right to zero)
  //      + signer_public_key(32B)
  //      + timestamp(8B, u64 LE) + nonce(16B)。旧 48B 槽位不兼容并直接拒绝。 / + timestamp(8B, u64 LE) + nonce(16B). The old 48B slot is incompatible and directly rejected.
  static DecodedPayload? _decodeClearingDecrypt(Uint8List bytes) {
    if (bytes.length != _clearingDecryptPayloadLen) {
      return null;
    }
    final cidRead = _readFixedInstitutionCidSlot(bytes, _binaryPrefixLen);
    if (cidRead == null) {
      return null;
    }

    return DecodedPayload(
      action: 'clearing_decrypt',
      summary: _text("清算解密授权 - {arg0}", [(cidRead.$1).toString()]),
      fields: {
        'cid_number': cidRead.$1,
        'signer_public_key': _bytesToLowerHex(
          bytes.sublist(cidRead.$2, cidRead.$2 + 32),
        ),
      },
    );
  }

  /// 严格读取右补零的 32 字节机构 CID 槽。 / Strictly read the 32-byte institutional CID slot with the right filling zero.
  static (String, int)? _readFixedInstitutionCidSlot(
    Uint8List bytes,
    int offset,
  ) {
    if (offset < 0 || offset + _institutionCidSlotLen > bytes.length) {
      return null;
    }
    final slot = bytes.sublist(offset, offset + _institutionCidSlotLen);
    final zeroIndex = slot.indexOf(0);
    final textLength = zeroIndex < 0 ? slot.length : zeroIndex;
    if (textLength == 0 || slot.sublist(textLength).any((byte) => byte != 0)) {
      return null;
    }
    final cidNumber = utf8.decode(slot.sublist(0, textLength));
    if (!_isStructuredInstitutionCid(cidNumber)) {
      return null;
    }
    return (cidNumber, offset + _institutionCidSlotLen);
  }

  // 公权机构模块30或私权机构模块31的资料更新调用，调用索引为6。 SCALE顺序：机构CID、机构全称、机构简称、操作人CID和操作人岗位码。
  // PublicEntity(30) / PrivateEntity(31) / update_institution_info(6)
  // SCALE: cid_number + full_name + short_name + full_name_zh + short_name_zh + full_name_en + short_name_en + actor_cid_number + actor_role_code。
  static DecodedPayload? _decodeUpdateInstitutionInfo(
    Uint8List bytes, {
    required String action,
    required String entityLabel,
  }) {
    var offset = 2;
    final cidRead = _readCidNumber(bytes, offset);
    if (cidRead == null) {
      return null;
    }
    final cidNumber = cidRead.$1;
    offset = cidRead.$2;
    final fullNameRead = _readInstitutionName(bytes, offset);
    if (fullNameRead == null || fullNameRead.$1.isEmpty) {
      return null;
    }
    final fullName = fullNameRead.$1;
    offset = fullNameRead.$2;
    final shortNameRead = _readInstitutionName(bytes, offset);
    if (shortNameRead == null || shortNameRead.$1.isEmpty) {
      return null;
    }
    final shortName = shortNameRead.$1;
    offset = shortNameRead.$2;
    final fullNameZhRead = _readInstitutionName(bytes, offset);
    if (fullNameZhRead == null || fullNameZhRead.$1.isEmpty) {
      return null;
    }
    offset = fullNameZhRead.$2;
    final shortNameZhRead = _readInstitutionName(bytes, offset);
    if (shortNameZhRead == null || shortNameZhRead.$1.isEmpty) {
      return null;
    }
    offset = shortNameZhRead.$2;
    final fullNameEnRead = _readInstitutionName(bytes, offset);
    if (fullNameEnRead == null || fullNameEnRead.$1.isEmpty) {
      return null;
    }
    offset = fullNameEnRead.$2;
    final shortNameEnRead = _readInstitutionName(bytes, offset);
    if (shortNameEnRead == null || shortNameEnRead.$1.isEmpty) {
      return null;
    }
    offset = shortNameEnRead.$2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: action,
      summary: _text("更新{arg0}「{arg1}」({arg2})", [
        (entityLabel).toString(),
        (fullName).toString(),
        (cidNumber).toString(),
      ]),
      fields: {
        'cid_number': cidNumber,
        'full_name': fullName,
        'short_name': shortName,
        'full_name_zh': fullNameZhRead.$1,
        'short_name_zh': shortNameZhRead.$1,
        'full_name_en': fullNameEnRead.$1,
        'short_name_en': shortNameEnRead.$1,
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
      },
    );
  }

  // 公权机构模块30或私权机构模块31的增加机构账户提案，调用索引为7。 SCALE顺序：机构CID、由有界字节向量组成的账户名列表，以及提案人岗位码。
  // PublicEntity(30) / PrivateEntity(31) / propose_add_institution_account(7)
  // SCALE: cid_number + account_names:Vec<BoundedVec<u8>> + proposer_role_code。
  static DecodedPayload? _decodeAddInstitutionAccount(
    Uint8List bytes, {
    required String action,
    required String entityLabel,
  }) {
    var offset = 2;
    final cidRead = _readCidNumber(bytes, offset);
    if (cidRead == null) {
      return null;
    }
    final cidNumber = cidRead.$1;
    offset = cidRead.$2;
    final (accountCount, countSize) = _decodeCompactU32(bytes, offset);
    if (countSize == 0 || accountCount == 0) {
      return null;
    }
    offset += countSize;
    final accountNames = <String>[];
    for (var index = 0; index < accountCount; index++) {
      final accountNameRead = _readBoundedUtf8(bytes, offset);
      if (accountNameRead == null ||
          accountNameRead.$1.isEmpty ||
          accountNames.contains(accountNameRead.$1)) {
        return null;
      }
      accountNames.add(accountNameRead.$1);
      offset = accountNameRead.$2;
    }
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: action,
      summary: _text("为{arg0} {arg1} 新增 {arg2} 个机构账户", [
        (entityLabel).toString(),
        (cidNumber).toString(),
        (accountCount).toString(),
      ]),
      fields: {
        'cid_number': cidNumber,
        'account_names': accountNames.join('、'),
        'account_count': accountCount.toString(),
        'actor_cid_number': cidNumber,
        'actor_role_code': roleRead.$1,
      },
    );
  }

  // PublicEntity(30) / PrivateEntity(31)：call8是治理结构，call9是独立岗位登记结构。 / PublicEntity(30) / PrivateEntity(31): call8 is the governance structure, and call9 is the independent job registration structure.
  static DecodedPayload? _decodeProposeInstitutionGovernance(
    Uint8List bytes, {
    required String action,
    required String entityLabel,
    required bool isPublic,
  }) {
    final cid = _readCidNumber(bytes, 2);
    if (cid == null) {
      return null;
    }
    final governance = _readRoleGovernance(bytes, cid.$2, isPublic: isPublic);
    if (governance == null) {
      return null;
    }
    final actor = _readCidNumber(bytes, governance.$2);
    if (actor == null) {
      return null;
    }
    final role = _readRoleCode(bytes, actor.$2);
    if (role == null || !_hasValidSigningTail(bytes, role.$2)) {
      return null;
    }
    final fields = <String, String>{
      'cid_number': cid.$1,
      'governance_action': '岗位/任职治理',
      'governance_detail': governance.$1,
      'actor_cid_number': actor.$1,
      'proposer_role_code': role.$1,
      'fee_payer_description': _reviewValue('fee_payer_description', {
        'actor_cid_number': actor.$1,
      }),
    };
    return DecodedPayload(
      action: action,
      summary: _text("{arg0} {arg1} 发起岗位/任职治理", [
        (entityLabel).toString(),
        (cid.$1).toString(),
      ]),
      fields: fields,
    );
  }

  /// 完整审阅call11，权限替换、共同阈值、岗位及状态指纹均来自签名字节。 / Review call11 completely. Permission replacement, common thresholds, position and status fingerprints all come from signature bytes.
  static DecodedPayload? _decodeInstitutionPolicy(
    Uint8List bytes, {
    required String action,
    required String entityLabel,
  }) {
    final cid = _readCidNumber(bytes, 2);
    if (cid == null) {
      return null;
    }
    var offset = cid.$2;
    final (count, size) = _decodeCompactU32(bytes, offset);
    if (size == 0 || count > 64) {
      return null;
    }
    offset += size;
    final details = <String>[];
    final seen = <String>{};
    for (var index = 0; index < count; index++) {
      final role = _readRoleCode(bytes, offset);
      if (role == null || !role.$1.startsWith('R_') || !seen.add(role.$1)) {
        return null;
      }
      details.add('替换岗位${role.$1}的全部原生权限');
      final permissions = _skipRolePermissionSpecs(
        bytes,
        role.$2,
        details: details,
      );
      if (permissions == null || permissions.$1 == 0) {
        return null;
      }
      offset = permissions.$2;
    }
    if (offset >= bytes.length) {
      return null;
    }
    final tag = bytes[offset++];
    if (tag == 1) {
      if (offset + 4 > bytes.length) {
        return null;
      }
      final threshold = _readU32Le(bytes, offset);
      offset += 4;
      if (threshold < 2) {
        return null;
      }
      details.add('共同阈值改为$threshold（按原阈值批准，执行后影响后续提案）');
    } else if (tag != 0 || count == 0) {
      return null;
    }
    final proposer = _readRoleCode(bytes, offset);
    if (proposer == null || proposer.$2 + 32 > bytes.length) {
      return null;
    }
    offset = proposer.$2;
    final stateHash = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    offset += 32;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: action,
      summary: _text("{arg0} {arg1} 发起原生政策", [
        (entityLabel).toString(),
        (cid.$1).toString(),
      ]),
      fields: {
        'cid_number': cid.$1,
        'governance_detail': details.join('；'),
        'proposer_role_code': proposer.$1,
        'expected_state_hash': stateHash,
        'fee_payer_description': _reviewValue('fee_payer_description', {
          'actor_cid_number': cid.$1,
        }),
      },
    );
  }

  // 登记只含role_mutations、assignment_changes；没有旧治理枚举或法代Option槽。 / The registration only contains role_mutations and assignment_changes; there is no old governance enumeration or legal generation Option slot.
  static DecodedPayload? _decodeRegisterInstitutionRoles(
    Uint8List bytes, {
    required String action,
    required String entityLabel,
    required bool isPublic,
  }) {
    final cid = _readCidNumber(bytes, 2);
    if (cid == null) {
      return null;
    }
    final registration = _readRoleGovernance(
      bytes,
      cid.$2,
      registration: true,
      isPublic: isPublic,
    );
    if (registration == null) {
      return null;
    }
    final actor = _readCidNumber(bytes, registration.$2);
    if (actor == null) {
      return null;
    }
    final role = _readRoleCode(bytes, actor.$2);
    if (role == null) {
      return null;
    }
    var offset = role.$2;
    if (offset + 33 > bytes.length) {
      return null;
    }
    final stateHash = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    offset += 32;
    final thresholdTag = bytes[offset++];
    String threshold;
    if (thresholdTag == 0) {
      if (registration.$3 != 0) {
        return null;
      }
      threshold = 'none';
    } else if (thresholdTag == 1 && offset + 4 <= bytes.length) {
      final value = _readU32Le(bytes, offset);
      if (value < 2 || registration.$3 == 0) {
        return null;
      }
      threshold = value.toString();
      offset += 4;
    } else {
      return null;
    }
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final fields = <String, String>{
      'cid_number': cid.$1,
      'governance_action': registration.$3 > 0 ? '首次岗位配置' : '岗位任职配置',
      'governance_detail': registration.$1,
      'actor_cid_number': actor.$1,
      'actor_role_code': role.$1,
      'expected_state_hash': stateHash,
      'initial_threshold': threshold,
      'fee_payer_description': _reviewValue('fee_payer_description', {
        'actor_cid_number': actor.$1,
      }),
    };
    return DecodedPayload(
      action: action,
      summary: _text("注册局配置{arg0} {arg1} 的岗位任职", [
        (entityLabel).toString(),
        (cid.$1).toString(),
      ]),
      fields: fields,
      reviewFields: {
        ...fields,
        'initial_threshold': threshold == 'none' ? '沿用现有机构阈值' : threshold,
      },
    );
  }

  // 决议发行模块8的发行提案调用，调用索引为0。 / ResolutionIssue(8) / propose_issuance(0)
  //
  // 链端签名: / Chain signature:
  //   pub fn propose_issuance(
  //     origin,
  //     actor_cid_number: CidNumber,
  //     proposer_role_code: RoleCode,
  //     reason: ReasonOf<T>,                  // BoundedVec<u8>
  //     total_amount: BalanceOf<T>,           // u128 LE
  //     allocations: AllocationOf<T>,
  //         // BoundedVec<{ recipient: AccountId32, amount: u128 }>
  //   )
  //
  // 全国人口快照随联合提案创建由投票引擎内联生成，本交易只携带发行内容。 / The national population snapshot is generated by the voting engine inline with the creation of the joint proposal, and this transaction only carries the published content.
  static DecodedPayload? _decodeProposeResolutionIssuance(Uint8List bytes) {
    if (bytes.length < 3) {
      return null;
    }
    var offset =
        2; // 跳过 pallet_index + call_index / Skip pallet_index + call_index

    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    final actorCidNumber = actorRead.$1;
    offset = actorRead.$2;

    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;

    // reason: Vec<u8>
    final (reasonLen, reasonLenSize) = _decodeCompactU32(bytes, offset);
    if (reasonLenSize == 0) {
      return null;
    }
    offset += reasonLenSize;
    if (offset + reasonLen > bytes.length) {
      return null;
    }
    var reason = '';
    if (reasonLen > 0) {
      reason = utf8.decode(
        bytes.sublist(offset, offset + reasonLen),
        allowMalformed: true,
      );
    }
    offset += reasonLen;

    // total_amount: u128 LE(16B 非 Compact) / total_amount: u128 LE(16B non-Compact)
    if (offset + 16 > bytes.length) {
      return null;
    }
    final totalAmountFen = _readU128Le(bytes, offset);
    offset += 16;

    // 分配列表是有界向量；每项包含32字节收款账户和16字节金额。 / allocations: BoundedVec<{ recipient(32) + amount(16) }>
    final (allocLen, allocLenSize) = _decodeCompactU32(bytes, offset);
    offset += allocLenSize;
    if (offset + allocLen * 48 > bytes.length) {
      return null;
    }
    offset += allocLen * 48;

    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }

    final amountYuan = _fenToYuan(totalAmountFen);

    return DecodedPayload(
      action: 'propose_issuance',
      summary: _text("决议发行 {arg0} {arg1}（{arg2} 项分配）", [
        (amountYuan).toString(),
        (_unit).toString(),
        (allocLen).toString(),
      ]),
      fields: {
        'actor_cid_number': actorCidNumber,
        'proposer_role_code': roleRead.$1,
        'reason': reason,
        'amount_yuan': '$amountYuan $_unit',
        'allocation_count': allocLen.toString(),
      },
    );
  }

  // 链上发行模块23的发行提案，调用索引为0。 SCALE顺序：操作人CID、操作人岗位码、执行账户、资产类别、名称、符号、描述、u8精度和u128初始发行量。
  // OnchainIssue(23) / propose_issue(0)
  // SCALE:actor_cid_number + actor_role_code + execution_account_id
  //   + AssetClass + name + symbol
  //   + description + decimals:u8 + initial_supply:u128。
  static DecodedPayload? _decodeProposeAssetIssue(Uint8List bytes) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (offset + 32 + 1 > bytes.length) {
      return null;
    }
    final executionAccount = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    final assetClass = switch (bytes[offset++]) {
      0 => 'Plain',
      1 => 'Pegged',
      _ => null,
    };
    if (assetClass == null) {
      return null;
    }

    final nameRead = _readStrictBoundedUtf8(bytes, offset, maxLength: 64);
    if (nameRead == null) {
      return null;
    }
    offset = nameRead.$2;
    final symbolRead = _readStrictBoundedUtf8(bytes, offset, maxLength: 16);
    if (symbolRead == null) {
      return null;
    }
    offset = symbolRead.$2;
    final descriptionRead = _readStrictBoundedUtf8(
      bytes,
      offset,
      maxLength: 256,
    );
    if (descriptionRead == null) {
      return null;
    }
    offset = descriptionRead.$2;
    if (offset + 1 + 16 > bytes.length) {
      return null;
    }
    final decimals = bytes[offset++];
    if (decimals > 18) {
      return null;
    }
    final initialSupply = _readU128Le(bytes, offset);
    offset += 16;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }

    return DecodedPayload(
      action: 'propose_asset_issue',
      summary: _text("发行资产 {arg0}（{arg1}），初始供应 {arg2}", [
        (nameRead.$1).toString(),
        (symbolRead.$1).toString(),
        (_formatRawAssetAmount(initialSupply, decimals)).toString(),
      ]),
      fields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'execution_account_id': executionAccount,
        'asset_class': assetClass,
        'asset_name': nameRead.$1,
        'asset_symbol': symbolRead.$1,
        'asset_description': descriptionRead.$1,
        'decimals': decimals.toString(),
        'initial_supply_raw': initialSupply.toString(),
      },
    );
  }

  // 链上发行模块23的增发提案，调用索引为1。 SCALE顺序：操作人CID、u32资产编号、32字节目标账户和u128金额。
  // OnchainIssue(23) / propose_mint(1)
  // SCALE:actor_cid_number + asset_id:u32 + to:AccountId32 + amount:u128。
  static DecodedPayload? _decodeProposeAssetMint(Uint8List bytes) {
    final header = _readOnchainAssetHeader(bytes, withActorRole: true);
    if (header == null) {
      return null;
    }
    var offset = header.next;
    if (offset + 32 + 16 > bytes.length) {
      return null;
    }
    final to = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    final amount = _readU128Le(bytes, offset);
    offset += 16;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: 'propose_asset_mint',
      summary: _text("资产 #{arg0} 增发 {arg1} raw 到 {arg2}", [
        (header.assetId).toString(),
        (amount.toString()).toString(),
        (_truncateAddress(to)).toString(),
      ]),
      fields: {
        'actor_cid_number': header.actorCidNumber,
        'actor_role_code': header.actorRoleCode!,
        'asset_id': header.assetId.toString(),
        'recipient_account_id': to,
        'amount_raw': amount.toString(),
      },
    );
  }

  // 链上发行模块23的销毁提案，调用索引为2。 SCALE顺序：操作人CID、u32资产编号、32字节来源账户和u128金额。
  // OnchainIssue(23) / propose_burn(2)
  // SCALE:actor_cid_number + asset_id:u32 + from:AccountId32 + amount:u128。
  static DecodedPayload? _decodeProposeAssetBurn(Uint8List bytes) {
    final header = _readOnchainAssetHeader(bytes, withActorRole: true);
    if (header == null) {
      return null;
    }
    var offset = header.next;
    if (offset + 32 + 16 > bytes.length) {
      return null;
    }
    final from = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    final amount = _readU128Le(bytes, offset);
    offset += 16;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: 'propose_asset_burn',
      summary: _text("资产 #{arg0} 从 {arg1} 销毁 {arg2} raw", [
        (header.assetId).toString(),
        (_truncateAddress(from)).toString(),
        (amount.toString()).toString(),
      ]),
      fields: {
        'actor_cid_number': header.actorCidNumber,
        'actor_role_code': header.actorRoleCode!,
        'asset_id': header.assetId.toString(),
        'sender_account_id': from,
        'amount_raw': amount.toString(),
      },
    );
  }

  // 链上发行模块23的关闭资产提案，调用索引为3。 SCALE顺序：操作人CID和u32资产编号。
  // OnchainIssue(23) / propose_close(3)
  // SCALE:actor_cid_number + asset_id:u32。
  static DecodedPayload? _decodeProposeAssetClose(Uint8List bytes) {
    final header = _readOnchainAssetHeader(bytes, withActorRole: true);
    if (header == null || !_hasValidSigningTail(bytes, header.next)) {
      return null;
    }
    return DecodedPayload(
      action: 'propose_asset_close',
      summary: _text("关闭资产 #{arg0}", [(header.assetId).toString()]),
      fields: {
        'actor_cid_number': header.actorCidNumber,
        'actor_role_code': header.actorRoleCode!,
        'asset_id': header.assetId.toString(),
      },
    );
  }

  // 链上发行模块23的转移提案，调用索引为4。 SCALE顺序：操作人CID、u32资产编号、来源账户、目标账户和u128金额。
  // OnchainIssue(23) / propose_transfer(4)
  // SCALE:actor_cid_number + asset_id:u32 + from + to + amount:u128。
  static DecodedPayload? _decodeProposeAssetTransfer(Uint8List bytes) {
    final header = _readOnchainAssetHeader(bytes, withActorRole: true);
    if (header == null) {
      return null;
    }
    var offset = header.next;
    if (offset + 32 + 32 + 16 > bytes.length) {
      return null;
    }
    final from = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    final to = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    final amount = _readU128Le(bytes, offset);
    offset += 16;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: 'propose_asset_transfer',
      summary: _text("资产 #{arg0} 划转 {arg1} raw：{arg2} → {arg3}", [
        (header.assetId).toString(),
        (amount.toString()).toString(),
        (_truncateAddress(from)).toString(),
        (_truncateAddress(to)).toString(),
      ]),
      fields: {
        'actor_cid_number': header.actorCidNumber,
        'actor_role_code': header.actorRoleCode!,
        'asset_id': header.assetId.toString(),
        'sender_account_id': from,
        'recipient_account_id': to,
        'amount_raw': amount.toString(),
      },
    );
  }

  // 链上发行模块23的监管冻结或解冻提案，调用索引分别为10和11。 SCALE顺序：操作人CID、操作人岗位码、u32资产编号、32字节目标账户和32字节原因哈希。
  // OnchainIssue(23) / propose_monitor_freeze(10) / unfreeze(11)
  // SCALE:actor_cid_number + actor_role_code + asset_id:u32 + who:AccountId32 + reason_hash:[u8;32]。
  static DecodedPayload? _decodeProposeMonitorFreeze(
    Uint8List bytes, {
    required bool unfreeze,
  }) {
    final header = _readOnchainAssetHeader(bytes, withActorRole: true);
    if (header == null) {
      return null;
    }
    var offset = header.next;
    if (offset + 32 + 32 > bytes.length) {
      return null;
    }
    final who = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    final reasonHash = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: unfreeze ? 'propose_monitor_unfreeze' : 'propose_monitor_freeze',
      summary: _text("{arg0}资产 #{arg1} 持仓 {arg2}", [
        (unfreeze ? _text("解冻") : _text("冻结")).toString(),
        (header.assetId).toString(),
        (_truncateAddress(who)).toString(),
      ]),
      fields: {
        'actor_cid_number': header.actorCidNumber,
        'actor_role_code': header.actorRoleCode!,
        'asset_id': header.assetId.toString(),
        'account_id': who,
        'reason_hash': reasonHash,
      },
    );
  }

  // 链上发行模块23的监管没收提案，调用索引为12。 SCALE顺序：操作人CID、操作人岗位码、u32资产编号、目标账户、u128金额和原因哈希。
  // OnchainIssue(23) / propose_monitor_confiscate(12)
  // SCALE:actor_cid_number + actor_role_code + asset_id:u32 + who + amount:u128 + reason_hash。
  static DecodedPayload? _decodeProposeMonitorConfiscate(Uint8List bytes) {
    final header = _readOnchainAssetHeader(bytes, withActorRole: true);
    if (header == null) {
      return null;
    }
    var offset = header.next;
    if (offset + 32 + 16 + 32 > bytes.length) {
      return null;
    }
    final who = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    final amount = _readU128Le(bytes, offset);
    offset += 16;
    final reasonHash = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: 'propose_monitor_confiscate',
      summary: _text("监管扣押资产 #{arg0} {arg1} raw（{arg2}）", [
        (header.assetId).toString(),
        (amount.toString()).toString(),
        (_truncateAddress(who)).toString(),
      ]),
      fields: {
        'actor_cid_number': header.actorCidNumber,
        'actor_role_code': header.actorRoleCode!,
        'asset_id': header.assetId.toString(),
        'account_id': who,
        'amount_raw': amount.toString(),
        'reason_hash': reasonHash,
      },
    );
  }

  // 链上发行模块23的监管强制转移提案，调用索引为13。 SCALE顺序：操作人CID、操作人岗位码、u32资产编号、来源账户、目标账户、u128金额和原因哈希。
  // OnchainIssue(23) / propose_monitor_force_transfer(13)
  // SCALE:actor_cid_number + actor_role_code + asset_id:u32 + from + to + amount:u128 + reason_hash。
  static DecodedPayload? _decodeProposeMonitorForceTransfer(Uint8List bytes) {
    final header = _readOnchainAssetHeader(bytes, withActorRole: true);
    if (header == null) {
      return null;
    }
    var offset = header.next;
    if (offset + 32 + 32 + 16 + 32 > bytes.length) {
      return null;
    }
    final from = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    final to = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    final amount = _readU128Le(bytes, offset);
    offset += 16;
    final reasonHash = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: 'propose_monitor_force_transfer',
      summary: _text("监管划转资产 #{arg0} {arg1} raw：{arg2} → {arg3}", [
        (header.assetId).toString(),
        (amount.toString()).toString(),
        (_truncateAddress(from)).toString(),
        (_truncateAddress(to)).toString(),
      ]),
      fields: {
        'actor_cid_number': header.actorCidNumber,
        'actor_role_code': header.actorRoleCode!,
        'asset_id': header.assetId.toString(),
        'sender_account_id': from,
        'recipient_account_id': to,
        'amount_raw': amount.toString(),
        'reason_hash': reasonHash,
      },
    );
  }

  // 链上发行模块23的监管强制关闭提案，调用索引为14。 SCALE顺序：操作人CID、操作人岗位码、u32资产编号和32字节原因哈希。
  // OnchainIssue(23) / propose_monitor_force_close(14)
  // SCALE:actor_cid_number + actor_role_code + asset_id:u32 + reason_hash:[u8;32]。
  static DecodedPayload? _decodeProposeMonitorForceClose(Uint8List bytes) {
    final header = _readOnchainAssetHeader(bytes, withActorRole: true);
    if (header == null) {
      return null;
    }
    var offset = header.next;
    if (offset + 32 > bytes.length) {
      return null;
    }
    final reasonHash = _bytesToLowerHex(
      Uint8List.fromList(bytes.sublist(offset, offset + 32)),
    );
    offset += 32;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: 'propose_monitor_force_close',
      summary: _text("监管封禁资产 #{arg0}", [(header.assetId).toString()]),
      fields: {
        'actor_cid_number': header.actorCidNumber,
        'actor_role_code': header.actorRoleCode!,
        'asset_id': header.assetId.toString(),
        'reason_hash': reasonHash,
      },
    );
  }

  static ({
    String actorCidNumber,
    String? actorRoleCode,
    int assetId,
    int next,
  })?
  _readOnchainAssetHeader(Uint8List bytes, {bool withActorRole = false}) {
    final actorRead = _readCidNumber(bytes, 2);
    if (actorRead == null) {
      return null;
    }
    var offset = actorRead.$2;
    String? actorRoleCode;
    if (withActorRole) {
      final roleRead = _readRoleCode(bytes, offset);
      if (roleRead == null) {
        return null;
      }
      actorRoleCode = roleRead.$1;
      offset = roleRead.$2;
    }
    if (offset + 4 > bytes.length) {
      return null;
    }
    final assetId = _readU32Le(bytes, offset);
    return (
      actorCidNumber: actorRead.$1,
      actorRoleCode: actorRoleCode,
      assetId: assetId,
      next: offset + 4,
    );
  }

  static String _formatRawAssetAmount(BigInt amount, int decimals) {
    if (decimals == 0) {
      return amount.toString();
    }
    final padded = amount.toString().padLeft(decimals + 1, '0');
    final split = padded.length - decimals;
    return '${padded.substring(0, split)}.${padded.substring(split)}';
  }

  // Personal(7) / propose_create(0)
  // 格式：[7][0][BoundedVec account_name][BoundedVec<Admin> admins][u32 regular_threshold][u128 amount] / Format: [7][0][BoundedVec account_name][BoundedVec<Admin> admins][u32 regular_threshold][u128 amount]
  // 个人多签独立 pallet,MODULE_TAG = b"per-mgmt"。 / Individual multi-sign independent pallet, MODULE_TAG = b"per-mgmt".
  // 机构生命周期模块 call=3 留洞不复用。 / Mechanism lifecycle module call=3 leave holes and do not reuse.
  static DecodedPayload? _decodeProposeCreatePersonal(Uint8List bytes) {
    if (bytes.length < 2 + 1 + 1 + 32 * 2 + 16) {
      return null;
    }
    var offset = 2;

    // 账户名字段account_name：有界字节向量。 / account_name: BoundedVec<u8>
    final (accountNameLen, accountNameLenSize) = _decodeCompactU32(
      bytes,
      offset,
    );
    offset += accountNameLenSize;
    if (offset + accountNameLen > bytes.length) {
      return null;
    }
    final accountName = utf8.decode(
      bytes.sublist(offset, offset + accountNameLen),
      allowMalformed: true,
    );
    offset += accountNameLen;

    final adminsRead = _readAdminPersons(
      bytes,
      offset,
      minCount: 2,
      maxCount: 64,
    );
    if (adminsRead == null) {
      return null;
    }
    final admins = adminsRead.$1;
    final adminsLen = admins.length;
    offset = adminsRead.$2;

    if (offset + 4 + 16 > bytes.length) {
      return null;
    }
    if (!_hasValidSigningTail(bytes, offset + 4 + 16)) {
      return null;
    }
    final regularThreshold =
        bytes[offset] |
        (bytes[offset + 1] << 8) |
        (bytes[offset + 2] << 16) |
        (bytes[offset + 3] << 24);
    offset += 4;
    final minThreshold = _minimumRegularThreshold(adminsLen);
    if (regularThreshold < minThreshold || regularThreshold > adminsLen) {
      return null;
    }

    // 金额字段amount：u128。 / amount: u128
    final amountFen = _readU128Le(bytes, offset);
    final amountYuan = _fenToYuan(amountFen);

    return DecodedPayload(
      action: 'propose_create_personal',
      summary: _text(
        "创建个人多签「{arg0}」（{arg1} 管理员，普通阈值 {arg2}，注册全员同意，入金 {arg3} {arg4}）",
        [
          (accountName).toString(),
          (adminsLen).toString(),
          (regularThreshold).toString(),
          (amountYuan).toString(),
          (_unit).toString(),
        ],
      ),
      fields: {
        'account_name': accountName,
        'admins': _adminMachineValue(admins),
        'admins_len': adminsLen.toString(),
        'regular_threshold': '$regularThreshold/$adminsLen',
        'create_threshold': '$adminsLen/$adminsLen',
        'amount_yuan': '$amountYuan $_unit',
      },
      reviewFields: {
        'account_name': accountName,
        'admins': _adminReviewValue(admins),
        'admins_len': adminsLen.toString(),
        'regular_threshold': '$regularThreshold/$adminsLen',
        'create_threshold': '$adminsLen/$adminsLen',
        'amount_yuan': '$amountYuan $_unit',
      },
    );
  }

  // 公权机构模块30或私权机构模块31的关闭机构提案，调用索引为1。 / PublicEntity(30) / PrivateEntity(31) / propose_close_*_institution(1)
  /// 机构自定义账户关闭提案。 / Institutional custom account closure proposal.
  /// SCALE:actor_cid_number + proposer_role_code + institution_account_id
  /// + beneficiary_account_id。
  static DecodedPayload? _decodeProposeCloseInstitution(
    Uint8List bytes, {
    required String action,
    required String entityLabel,
  }) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    final actorCidNumber = actorRead.$1;
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (bytes.length < offset + 64) {
      return null;
    }
    final accountId = bytes.sublist(offset, offset + 32);
    offset += 32;
    final beneficiaryId = bytes.sublist(offset, offset + 32);
    offset += 32;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final account = _bytesToLowerHex(Uint8List.fromList(accountId));
    final beneficiary = _bytesToLowerHex(Uint8List.fromList(beneficiaryId));
    return DecodedPayload(
      action: action,
      summary: _text("提案关闭{arg0}账户 {arg1}(余额转 {arg2})", [
        (entityLabel).toString(),
        (_truncateAddress(account)).toString(),
        (_truncateAddress(beneficiary)).toString(),
      ]),
      fields: {
        'actor_cid_number': actorCidNumber,
        'proposer_role_code': roleRead.$1,
        'institution_account_id': account,
        'beneficiary_account_id': beneficiary,
      },
    );
  }

  static DecodedPayload? _decodeProposeClose(
    Uint8List bytes, {
    required String action,
    required String summaryLabel,
  }) {
    // call_data: 2 + 32 + 32 = 66
    if (bytes.length < 66 || !_hasValidSigningTail(bytes, 66)) {
      return null;
    }
    final multisigId = bytes.sublist(2, 34);
    final beneficiaryId = bytes.sublist(34, 66);
    final multisig = _bytesToLowerHex(Uint8List.fromList(multisigId));
    final beneficiary = _bytesToLowerHex(Uint8List.fromList(beneficiaryId));
    return DecodedPayload(
      action: action,
      summary: _text("提案关闭{arg0} {arg1}", [
        (summaryLabel).toString(),
        (_truncateAddress(multisig)).toString(),
      ]),
      fields: {'account_id': multisig, 'beneficiary_account_id': beneficiary},
    );
  }

  // Multisig(17) / propose_safety_fund(1)
  // 格式：[17][1][actor_cid_number:CidNumber][proposer_role_code:RoleCode] / Format: [17][1][actor_cid_number:CidNumber][proposer_role_code:RoleCode]
  //      [institution_account_id:32][beneficiary_account_id:32]
  //      [amount:u128][BoundedVec remark]
  static DecodedPayload? _decodeProposeSafetyFund(Uint8List bytes) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (offset + 32 + 32 + 16 > bytes.length) {
      return null;
    }
    final institutionAccount = bytes.sublist(offset, offset + 32);
    offset += 32;
    final beneficiaryId = bytes.sublist(offset, offset + 32);
    offset += 32;
    final beneficiary = _bytesToLowerHex(Uint8List.fromList(beneficiaryId));
    final amountFen = _readU128Le(bytes, offset);
    offset += 16;
    final amountYuan = _fenToYuan(amountFen);
    final (remarkLen, remarkLenSize) = _decodeCompactU32(bytes, offset);
    if (remarkLenSize == 0) {
      return null;
    }
    offset += remarkLenSize;
    if (offset + remarkLen > bytes.length) {
      return null;
    }
    if (!_hasValidSigningTail(bytes, offset + remarkLen)) {
      return null;
    }
    var remark = '';
    if (remarkLen > 0) {
      remark = utf8.decode(
        bytes.sublist(offset, offset + remarkLen),
        allowMalformed: true,
      );
    }
    return DecodedPayload(
      action: 'propose_safety_fund_transfer',
      summary: _text("安全基金转账 {arg0} {arg1} 给 {arg2}", [
        (amountYuan).toString(),
        (_unit).toString(),
        (_truncateAddress(beneficiary)).toString(),
      ]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'proposer_role_code': roleRead.$1,
        'institution_account_id': _bytesToLowerHex(
          Uint8List.fromList(institutionAccount),
        ),
        'operation_fee_payer_description': _reviewValue(
          'operation_fee_payer_description',
          {'actor_cid_number': actorRead.$1},
        ),
        'execution_fee_payer_description': _reviewValue(
          'execution_fee_payer_description',
          {'actor_cid_number': actorRead.$1},
        ),
        'beneficiary_account_id': beneficiary,
        'amount_yuan': '$amountYuan $_unit',
        'remark': remark,
      },
    );
  }

  // Multisig(17) / propose_sweep(2)
  // 格式：[17][2][actor_cid_number:CidNumber][proposer_role_code:RoleCode] / Format: [17][2][actor_cid_number:CidNumber][proposer_role_code:RoleCode]
  //      [institution_account_id:AccountId32][amount:u128]
  static DecodedPayload? _decodeProposeSweep(Uint8List bytes) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (offset + 32 + 16 > bytes.length) {
      return null;
    }
    final institutionBytes = bytes.sublist(offset, offset + 32);
    offset += 32;
    final institutionAccount = _bytesToLowerHex(
      Uint8List.fromList(institutionBytes),
    );
    final amountFen = _readU128Le(bytes, offset);
    offset += 16;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final amountYuan = _fenToYuan(amountFen);
    return DecodedPayload(
      action: 'propose_sweep_to_main',
      summary: _text("机构 {arg0} 费用账户划转 {arg1} {arg2}", [
        (actorRead.$1).toString(),
        (amountYuan).toString(),
        (_unit).toString(),
      ]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'proposer_role_code': roleRead.$1,
        'institution_account_id': institutionAccount,
        'operation_fee_payer_description': _reviewValue(
          'operation_fee_payer_description',
          {'actor_cid_number': actorRead.$1},
        ),
        'execution_fee_payer_description': _reviewValue(
          'execution_fee_payer_description',
          {'actor_cid_number': actorRead.$1},
        ),
        'amount_yuan': '$amountYuan $_unit',
      },
    );
  }

  // Destroy(13) / propose_destroy(0)
  // 格式：[13][0][actor_cid_number:CidNumber][proposer_role_code:RoleCode] / Format: [13][0][actor_cid_number:CidNumber][proposer_role_code:RoleCode]
  //      [institution_account_id:AccountId32][amount:u128]
  static DecodedPayload? _decodeProposeDestroy(Uint8List bytes) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (offset + 32 + 16 > bytes.length) {
      return null;
    }
    final institutionBytes = bytes.sublist(offset, offset + 32);
    offset += 32;
    final institutionAccount = _bytesToLowerHex(
      Uint8List.fromList(institutionBytes),
    );
    final amountFen = _readU128Le(bytes, offset);
    offset += 16;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final amountYuan = _fenToYuan(amountFen);
    return DecodedPayload(
      action: 'propose_destroy',
      summary: _text("机构 {arg0} 决议销毁 {arg1} {arg2}", [
        (actorRead.$1).toString(),
        (amountYuan).toString(),
        (_unit).toString(),
      ]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'proposer_role_code': roleRead.$1,
        'institution_account_id': institutionAccount,
        'operation_fee_payer_description': _reviewValue(
          'operation_fee_payer_description',
          {'actor_cid_number': actorRead.$1},
        ),
        'execution_fee_payer_description': _reviewValue(
          'execution_fee_payer_description',
          {'actor_cid_number': actorRead.$1},
        ),
        'amount_yuan': '$amountYuan $_unit',
      },
    );
  }

  // Personal(7.3)只变更个人成员；机构成员按entity岗位任职合同处理。 / Personal (7.3) only changes individual members; institutional members are handled according to the entity position contract.
  // 禁止把个人账户布局复用于机构CID。 / It is forbidden to reuse the layout of personal accounts with institutional CID.
  // 格式：[pallet][call][institution_code:[u8;4]][account:AccountId32] / Format: [pallet][call][institution_code:[u8;4]][account:AccountId32]
  //       [Compact<N>][admins:N*(account_id+family_name+given_name)]
  //       [new_threshold:u32_le]
  static DecodedPayload? _decodeProposeAdminSetChange(Uint8List bytes) {
    if (bytes.length < 75) {
      return null;
    }
    final palletIndex = bytes[0];
    final callIndex = bytes[1];
    var offset = 2;
    final code = InstitutionCode.codeToString(
      bytes.sublist(offset, offset + 4),
    );
    if (!_validAdminChangePalletForCode(palletIndex, callIndex, code)) {
      return null;
    }
    offset += 4;
    final accountBytes = bytes.sublist(offset, offset + 32);
    final accountHex = _bytesToLowerHex(accountBytes);
    offset += 32;

    final adminsRead = _readAdminPersons(
      bytes,
      offset,
      minCount: 2,
      maxCount: 64,
    );
    if (adminsRead == null) {
      return null;
    }
    final admins = adminsRead.$1;
    final adminsLen = admins.length;
    offset = adminsRead.$2;
    if (offset + 4 > bytes.length) {
      return null;
    }
    if (!_hasValidSigningTail(bytes, offset + 4)) {
      return null;
    }
    final newThreshold = _readU32Le(bytes, offset);
    if (!_validAdminChangeThreshold(code, adminsLen, newThreshold)) {
      return null;
    }
    final thresholdLabel = '$newThreshold/$adminsLen';
    final institutionLabel = InstitutionCode.codeLabel(code);
    final action = _adminSetChangeActionForPallet(palletIndex);

    return DecodedPayload(
      action: action,
      summary: _text("{arg0} 管理员集合变更：{arg1} → {arg2} 人，阈值 {arg3}", [
        (institutionLabel).toString(),
        (_bytesToCc58(accountBytes)).toString(),
        (adminsLen).toString(),
        (thresholdLabel).toString(),
      ]),
      fields: {
        'institution_code': institutionLabel,
        'account_id': accountHex,
        'admins': _adminMachineValue(admins),
      },
      reviewFields: {
        'institution_code': institutionLabel,
        'account_id': accountHex,
        'admins': _adminReviewValue(admins),
        'new_threshold': thresholdLabel,
      },
    );
  }

  // GRANDPA密钥模块15。 调用0顺序：CID、岗位码、新公钥、u64序号、u32到期值和64字节新密钥签名。 调用1顺序：CID、岗位码、新公钥、u64序号、u32到期值、64字节旧密钥签名和64字节新密钥签名。
  // GrandpaKey(15):
  // call 0 = cid + role + new_public_key + nonce:u64 + expires:u32 + new_sig:64
  // call 1 = cid + role + new_public_key + nonce:u64 + expires:u32 + old_sig:64 + new_sig:64
  static DecodedPayload? _decodeGrandpaKeyChange(
    Uint8List bytes, {
    required bool emergencyRecovery,
  }) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (offset + 32 > bytes.length) {
      return null;
    }
    final keyBytes = bytes.sublist(offset, offset + 32);
    offset += 32;
    if (offset + 12 > bytes.length) {
      return null;
    }
    final proofNonce = _readU64Le(bytes, offset);
    offset += 8;
    final proofExpiresAt = _readU32Le(bytes, offset);
    offset += 4;
    final proofSignatureBytes = emergencyRecovery ? 64 : 128;
    if (offset + proofSignatureBytes > bytes.length) {
      return null;
    }
    offset += proofSignatureBytes;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final keyHex = keyBytes
        .map((b) => b.toRadixString(16).padLeft(2, '0'))
        .join();
    return DecodedPayload(
      action: emergencyRecovery
          ? 'propose_emergency_grandpa_key_recovery'
          : 'schedule_grandpa_key_rotation',
      summary: emergencyRecovery
          ? _text("机构 {arg0} GRANDPA 密钥紧急恢复（本机构内部投票）", [
              (actorRead.$1).toString(),
            ])
          : _text("机构 {arg0} GRANDPA 密钥正常更换", [(actorRead.$1).toString()]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'new_public_key': '0x$keyHex',
        'proof_nonce': proofNonce.toString(),
        'proof_expires_at': proofExpiresAt.toString(),
      },
    );
  }

  // Legislation(25) 立法全文章节(章>节>条>款)SCALE 跳读 + 摘要统计。 / Legislation(25) Legislative full-text chapter (chapter>section>article>section) SCALE skip reading + summary statistics.
  //
  // 布局逐字段对齐 legislation-yuan 的链上编码： / Layout field-by-field alignment of legislation-yuan's on-chain code:
  //   ChaptersOf = Compact(count) + 每个 Chapter / ChaptersOf = Compact(count) + Each Chapter
  //   Chapter  = number:u32_le + title:BoundedVec<u8> + title_en:Option<BoundedVec<u8>>
  //            + sections:Compact(count)+Section[]
  //   Section  = number:u32_le + title + title_en + articles:Compact(count)+Article[]
  //   Article  = number:u32_le + title + title_en + body:BoundedVec<u8>
  //            + body_en:Option<BoundedVec<u8>> + clauses:Compact(count)+Clause[]
  //   Clause   = number:u32_le + text:BoundedVec<u8> + text_en:Option<BoundedVec<u8>>
  //
  // 字段序以链端 SCALE 布局为准，本端独立完成展示摘要解码。 / The field order is subject to the SCALE layout of the chain end, and this end independently completes the display summary decoding.
  // propose 解码只需「章数 / 条数」摘要,不逐条展开正文(QR 已是节点端构造的全文)。 / The decoding of propose only needs a summary of "number of chapters / number of bars", and does not expand the text one by one (QR is already the full text of the node-end construction).
  /// 跳过一个 `BoundedVec<u8>`(Compact 前缀 + 字节),返回新 offset;失败返回 -1。 / Skip a `BoundedVec<u8>` (Compact prefix + byte) and return a new offset; fail to return -1.
  static int _skipBoundedBytes(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return -1;
    }
    final (len, lenSize) = _decodeCompactU32(bytes, offset);
    if (lenSize == 0) {
      return -1;
    }
    offset += lenSize + len;
    if (offset > bytes.length) {
      return -1;
    }
    return offset;
  }

  /// 读取 UTF-8 `BoundedVec<u8>`，成功返回文本与新偏移。 / Read UTF-8 `BoundedVec<u8>` and successfully return the text and new offset.
  /// 名称必须满足Runtime的128字节、UTF-8及空白/控制字符限制。
  static (String, int)? _readInstitutionName(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return null;
    }
    final (length, prefix) = _decodeCompactU32(bytes, offset);
    final start = offset + prefix, end = start + length;
    if (prefix == 0 || length == 0 || length > 128 || end > bytes.length) {
      return null;
    }
    final text = utf8.decode(bytes.sublist(start, end), allowMalformed: false);
    if (text.trim() != text || RegExp(r'[\x00-\x1f\x7f-\x9f]').hasMatch(text)) {
      return null;
    }
    return (text, end);
  }

  static (String, int)? _readBoundedUtf8(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return null;
    }
    final (len, lenSize) = _decodeCompactU32(bytes, offset);
    if (lenSize == 0) {
      return null;
    }
    final start = offset + lenSize;
    final end = start + len;
    if (end > bytes.length) {
      return null;
    }
    return (utf8.decode(bytes.sublist(start, end), allowMalformed: true), end);
  }

  /// 跳过 `Option<BoundedVec<u8>>`(1 tag 字节 + Some 时载荷),返回新 offset;失败返回 -1。 / Skip `Option<BoundedVec<u8>>`(1 tag byte + Some time load), return a new offset; fail to return -1.
  static int _skipOptionBoundedBytes(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return -1;
    }
    final tag = bytes[offset];
    offset += 1;
    if (tag == 0) {
      return offset;
    } // 可选值为空：None。 / None
    if (tag != 1) {
      return -1; // 非法 Option tag → 红色拒签 / Illegal Option tag → Red visa refusal
    }
    return _skipBoundedBytes(bytes, offset);
  }

  /// 立法全文章节摘要(章数/条数)。返回 (新 offset, 章数, 条数);失败 offset = -1。 / Summary of the chapters of the full text of the legislation (number of chapters/number of articles). Return (new offset, number of chapters, number of bars); failure offset = -1.
  static (int, int, int) _scanChapters(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return (-1, 0, 0);
    }
    final (chapterCount, chapterCountSize) = _decodeCompactU32(bytes, offset);
    if (chapterCountSize == 0) {
      return (-1, 0, 0);
    }
    offset += chapterCountSize;
    var articleTotal = 0;

    for (var c = 0; c < chapterCount; c++) {
      // 章编号字段Chapter.number：u32。 / Chapter.number: u32
      if (offset + 4 > bytes.length) {
        return (-1, 0, 0);
      }
      offset += 4;
      // 章标题及其英文标题。 / Chapter.title + title_en
      offset = _skipBoundedBytes(bytes, offset);
      if (offset < 0) {
        return (-1, 0, 0);
      }
      offset = _skipOptionBoundedBytes(bytes, offset);
      if (offset < 0) {
        return (-1, 0, 0);
      }
      // 节列表 / sections
      final (sectionCount, sectionCountSize) = _decodeCompactU32(bytes, offset);
      if (sectionCountSize == 0) {
        return (-1, 0, 0);
      }
      offset += sectionCountSize;

      for (var s = 0; s < sectionCount; s++) {
        if (offset + 4 > bytes.length) {
          return (-1, 0, 0);
        }
        offset += 4; // 节编号 / Section.number
        offset = _skipBoundedBytes(bytes, offset);
        if (offset < 0) {
          return (-1, 0, 0);
        }
        offset = _skipOptionBoundedBytes(bytes, offset);
        if (offset < 0) {
          return (-1, 0, 0);
        }
        final (articleCount, articleCountSize) = _decodeCompactU32(
          bytes,
          offset,
        );
        if (articleCountSize == 0) {
          return (-1, 0, 0);
        }
        offset += articleCountSize;

        for (var a = 0; a < articleCount; a++) {
          if (offset + 4 > bytes.length) {
            return (-1, 0, 0);
          }
          offset += 4; // 条编号 / Article.number
          offset = _skipBoundedBytes(bytes, offset); // 标题。 / title
          if (offset < 0) {
            return (-1, 0, 0);
          }
          offset = _skipOptionBoundedBytes(bytes, offset); // title_en
          if (offset < 0) {
            return (-1, 0, 0);
          }
          offset = _skipBoundedBytes(bytes, offset); // 正文 / body
          if (offset < 0) {
            return (-1, 0, 0);
          }
          offset = _skipOptionBoundedBytes(bytes, offset); // body_en
          if (offset < 0) {
            return (-1, 0, 0);
          }
          final (clauseCount, clauseCountSize) = _decodeCompactU32(
            bytes,
            offset,
          );
          if (clauseCountSize == 0) {
            return (-1, 0, 0);
          }
          offset += clauseCountSize;

          for (var k = 0; k < clauseCount; k++) {
            if (offset + 4 > bytes.length) {
              return (-1, 0, 0);
            }
            offset += 4; // 款编号 / Clause.number
            offset = _skipBoundedBytes(bytes, offset); // 内容 / text
            if (offset < 0) {
              return (-1, 0, 0);
            }
            offset = _skipOptionBoundedBytes(bytes, offset); // text_en
            if (offset < 0) {
              return (-1, 0, 0);
            }
          }
          articleTotal += 1;
        }
      }
    }
    return (offset, chapterCount, articleTotal);
  }

  /// 院序列 Houses = Compact(count) + count×CidNumber。 / Houses = Compact(count) + count×CidNumber.
  /// 立法院组成只保存机构 CID，不允许机构账户充当机构身份。 / The Legislative Yuan consists of only the CID of the institution, and the institution account is not allowed to act as an institution.
  static (int, List<String>) _scanHouses(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return (-1, const []);
    }
    final (count, countSize) = _decodeCompactU32(bytes, offset);
    if (countSize == 0) {
      return (-1, const []);
    }
    offset += countSize;
    if (count == 0) {
      return (-1, const []);
    }
    final cidNumbers = <String>[];
    for (var i = 0; i < count; i++) {
      final cidRead = _readCidNumber(bytes, offset);
      if (cidRead == null || cidNumbers.contains(cidRead.$1)) {
        return (-1, const []);
      }
      cidNumbers.add(cidRead.$1);
      offset = cidRead.$2;
    }
    return (offset, cidNumbers);
  }

  /// 表决类型 5 类(对齐 legislation-yuan VoteType 枚举索引)。 / Vote type category 5 (align legislation-yuan VoteType enumeration index).
  static String? _voteTypeLabel(int index) {
    switch (index) {
      case 0:
        return '常规案';
      case 1:
        return '常规教育案';
      case 2:
        return '重要案';
      case 3:
        return '重要教育案';
      case 4:
        return '特别案（强制公投）';
      default:
        return null; // 越界枚举 → 红色拒签 / Boundary enumeration → Red visa refusal
    }
  }

  /// 法律层级 4 类(对齐 legislation-yuan Tier 枚举索引)。 / Legal hierarchy 4 (align legislation-yuan Tier enumeration index).
  static String? _tierLabel(int index) {
    switch (index) {
      case 0:
        return '宪法';
      case 1:
        return '国家级';
      case 2:
        return '省级';
      case 3:
        return '市级';
      default:
        return null;
    }
  }

  // 立法模块25的制定法律提案，调用索引为0。 SCALE顺序：模块25、调用0、u8法律层级、由两字节省代码和小端u16市代码组成的地域、议院CID列表、操作人CID、提案人岗位码、行政机构CID、可选立法机构CID、u8投票类型、标题、英文标题、章列表和小端u64生效时间。
  // Legislation(25) / propose_enact_law(0)
  // SCALE: [25][0][tier:u8][region:province[2]+city:u16_le][houses:Vec<CidNumber>]
  //        [actor_cid_number][proposer_role_code][executive_cid_number]
  //        [legislature_cid_number:Option<CidNumber>]
  //        [vote_type:u8][title][title_en][chapters][effective_at:u64_le]
  static DecodedPayload? _decodeProposeEnactLaw(Uint8List bytes) {
    if (bytes.length < 3) {
      return null;
    }
    var offset = 2;

    // tier: u8 枚举(立法入口禁止新立宪法,tier=0 视为非法 payload)。 / Tier: u8 enumeration (the legislative entrance prohibits the establishment of a new constitution, and tier=0 is regarded as illegal payload).
    if (offset >= bytes.length) {
      return null;
    }
    final tierIndex = bytes[offset++];
    final tierLabel = _tierLabel(tierIndex);
    if (tierLabel == null || tierIndex == 0) {
      return null;
    }

    // 固定四字节地域；不把字母省码变成整数，不对非法值使用默认值。 / Fixed four-byte region; do not turn the alphabetic code into an integer, and do not use default values for illegal values.
    if (offset + 4 > bytes.length) {
      return null;
    }
    final province = bytes.sublist(offset, offset + 2);
    final cityNumber = bytes[offset + 2] | (bytes[offset + 3] << 8);
    final nationwide = tierIndex == 1;
    if (nationwide
        ? province.any((byte) => byte != 0) || cityNumber != 0
        : province.any((byte) => byte < 65 || byte > 90) ||
              cityNumber > 999 ||
              (tierIndex == 2 && cityNumber != 0)) {
      return null;
    }
    final regionText = nationwide
        ? 'CN'
        : String.fromCharCodes(province) +
              (tierIndex == 3 ? cityNumber.toString().padLeft(3, '0') : '');
    offset += 4;

    // 议院列表。 / houses
    final (afterHouses, houseCidNumbers) = _scanHouses(bytes, offset);
    if (afterHouses < 0) {
      return null;
    }
    offset = afterHouses;

    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    final executiveRead = _readCidNumber(bytes, offset);
    if (executiveRead == null) {
      return null;
    }
    offset = executiveRead.$2;
    final legislatureRead = _readOptionalCidNumber(bytes, offset);
    if (legislatureRead == null) {
      return null;
    }
    offset = legislatureRead.$2;

    // vote_type: u8 枚举 / vote_type: u8 enumeration
    if (offset >= bytes.length) {
      return null;
    }
    final voteTypeIndex = bytes[offset++];
    final voteTypeLabel = _voteTypeLabel(voteTypeIndex);
    if (voteTypeLabel == null) {
      return null;
    }

    // 标题字段title：有界字节向量。 / title: BoundedVec<u8>
    final (titleLen, titleLenSize) = _decodeCompactU32(bytes, offset);
    if (titleLenSize == 0) {
      return null;
    }
    offset += titleLenSize;
    if (offset + titleLen > bytes.length) {
      return null;
    }
    final title = utf8.decode(
      bytes.sublist(offset, offset + titleLen),
      allowMalformed: true,
    );
    offset += titleLen;

    // 英文标题字段title_en：可选有界字节向量。 / title_en: Option<BoundedVec<u8>>
    offset = _skipOptionBoundedBytes(bytes, offset);
    if (offset < 0) {
      return null;
    }

    // chapters 摘要 / Chapters Summary
    final (afterChapters, chapterCount, articleTotal) = _scanChapters(
      bytes,
      offset,
    );
    if (afterChapters < 0) {
      return null;
    }
    offset = afterChapters;

    // effective_at: u64 LE unix 毫秒。 / effective_at: u64 LE unix milliseconds.
    if (offset + 8 > bytes.length) {
      return null;
    }
    final effectiveAt = _readU64Le(bytes, offset);
    offset += 8;

    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }

    return DecodedPayload(
      action: 'propose_enact_law',
      summary:
          _text("发起立法「{arg0}」（{arg1}·{arg2}，{arg3} 章 {arg4} 条，时间戳 {arg5} 生效）", [
            (title).toString(),
            (tierLabel).toString(),
            (voteTypeLabel).toString(),
            (chapterCount).toString(),
            (articleTotal).toString(),
            (effectiveAt).toString(),
          ]),
      fields: {
        'title': title,
        'tier': tierLabel,
        'vote_type': voteTypeLabel,
        'scope_code':
            regionText, // 复用原确认页字段及标签，省市保持原码。 / Reuse the original confirmation page fields and labels, and keep the original code in provinces and cities.
        'houses': houseCidNumbers.join('、'),
        'actor_cid_number': actorRead.$1,
        'proposer_role_code': roleRead.$1,
        'executive_cid_number': executiveRead.$1,
        if (legislatureRead.$1 != null)
          'legislature_cid_number': legislatureRead.$1!,
        'chapter_count': chapterCount.toString(),
        'article_count': articleTotal.toString(),
        'effective_at': effectiveAt.toString(),
      },
    );
  }

  // 立法模块25的修法提案，调用索引为1。 SCALE顺序：模块25、调用1、小端u64法律编号、操作人CID、提案人岗位码、行政机构CID、可选立法机构CID、u8投票类型、标题、英文标题、章列表和小端u64生效时间。
  // Legislation(25) / propose_amend_law(1)
  // SCALE: [25][1][law_id:u64_le][actor_cid_number][proposer_role_code][executive_cid_number]
  //        [legislature_cid_number:Option<CidNumber>][vote_type:u8][title]
  //        [title_en][chapters][effective_at:u64_le]
  static DecodedPayload? _decodeProposeAmendLaw(Uint8List bytes) {
    if (bytes.length < 10) {
      return null;
    }
    var offset = 2;

    final lawId = _readU64Le(bytes, offset);
    offset += 8;

    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    final executiveRead = _readCidNumber(bytes, offset);
    if (executiveRead == null) {
      return null;
    }
    offset = executiveRead.$2;
    final legislatureRead = _readOptionalCidNumber(bytes, offset);
    if (legislatureRead == null) {
      return null;
    }
    offset = legislatureRead.$2;

    if (offset >= bytes.length) {
      return null;
    }
    final voteTypeIndex = bytes[offset++];
    final voteTypeLabel = _voteTypeLabel(voteTypeIndex);
    if (voteTypeLabel == null) {
      return null;
    }

    final (titleLen, titleLenSize) = _decodeCompactU32(bytes, offset);
    if (titleLenSize == 0) {
      return null;
    }
    offset += titleLenSize;
    if (offset + titleLen > bytes.length) {
      return null;
    }
    final title = utf8.decode(
      bytes.sublist(offset, offset + titleLen),
      allowMalformed: true,
    );
    offset += titleLen;

    offset = _skipOptionBoundedBytes(bytes, offset);
    if (offset < 0) {
      return null;
    }

    final (afterChapters, chapterCount, articleTotal) = _scanChapters(
      bytes,
      offset,
    );
    if (afterChapters < 0) {
      return null;
    }
    offset = afterChapters;

    if (offset + 8 > bytes.length) {
      return null;
    }
    final effectiveAt = _readU64Le(bytes, offset);
    offset += 8;

    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }

    return DecodedPayload(
      action: 'propose_amend_law',
      summary: _text(
        "发起修法「{arg0}」（法律 #{arg1}·{arg2}，{arg3} 章 {arg4} 条，时间戳 {arg5} 生效）",
        [
          (title).toString(),
          (lawId).toString(),
          (voteTypeLabel).toString(),
          (chapterCount).toString(),
          (articleTotal).toString(),
          (effectiveAt).toString(),
        ],
      ),
      fields: {
        'law_id': lawId.toString(),
        'actor_cid_number': actorRead.$1,
        'proposer_role_code': roleRead.$1,
        'executive_cid_number': executiveRead.$1,
        if (legislatureRead.$1 != null)
          'legislature_cid_number': legislatureRead.$1!,
        'title': title,
        'vote_type': voteTypeLabel,
        'chapter_count': chapterCount.toString(),
        'article_count': articleTotal.toString(),
        'effective_at': effectiveAt.toString(),
      },
    );
  }

  // 立法模块25的废法提案，调用索引为2。 SCALE顺序：模块25、调用2、小端u64法律编号、操作人CID、提案人岗位码、行政机构CID、可选立法机构CID和u8投票类型。
  // Legislation(25) / propose_repeal_law(2)
  // SCALE: [25][2][law_id:u64_le][actor_cid_number][proposer_role_code][executive_cid_number]
  //        [legislature_cid_number:Option<CidNumber>][vote_type:u8]
  static DecodedPayload? _decodeProposeRepealLaw(Uint8List bytes) {
    if (bytes.length < 10) {
      return null;
    }
    var offset = 2;

    final lawId = _readU64Le(bytes, offset);
    offset += 8;

    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    final executiveRead = _readCidNumber(bytes, offset);
    if (executiveRead == null) {
      return null;
    }
    offset = executiveRead.$2;
    final legislatureRead = _readOptionalCidNumber(bytes, offset);
    if (legislatureRead == null) {
      return null;
    }
    offset = legislatureRead.$2;

    if (offset >= bytes.length) {
      return null;
    }
    final voteTypeIndex = bytes[offset++];
    final voteTypeLabel = _voteTypeLabel(voteTypeIndex);
    if (voteTypeLabel == null) {
      return null;
    }

    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }

    return DecodedPayload(
      action: 'propose_repeal_law',
      summary: _text("发起废法 法律 #{arg0}（{arg1}）", [
        (lawId).toString(),
        (voteTypeLabel).toString(),
      ]),
      fields: {
        'law_id': lawId.toString(),
        'actor_cid_number': actorRead.$1,
        'proposer_role_code': roleRead.$1,
        'executive_cid_number': executiveRead.$1,
        if (legislatureRead.$1 != null)
          'legislature_cid_number': legislatureRead.$1!,
        'vote_type': voteTypeLabel,
      },
    );
  }

  // LegislationVote(26) 签署类通用:proposal_id:u128_le + approve:bool。 / LegislationVote(26) Signing class general:proposal_id:u128_le + approve:bool.
  // 行政签署(3)/三人会签(4)/护宪终审(5) 同形。 / Administrative signature (3)/three-person signature (4)/constitutional protection final judgment (5) the same shape.
  // SCALE: [26][call][proposal_id:u128_le][approve:bool]
  static DecodedPayload? _decodeProposalApprove(
    Uint8List bytes, {
    required String action,
    required String summaryTemplate,
  }) {
    // call_data: 2 + 16 + 1 = 19
    if (bytes.length < 19 || !_hasValidSigningTail(bytes, 19)) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    final approveByte = bytes[18];
    if (approveByte > 1) {
      return null;
    }
    final approve = approveByte == 1;
    final voteText = approve ? _text("赞成") : _text("反对");
    return DecodedPayload(
      action: action,
      summary: summaryTemplate
          .replaceAll('{id}', proposalId.toString())
          .replaceAll('{vote}', voteText),
      fields: {
        'proposal_id': proposalId.toString(),
        'approve': approve.toString(),
      },
    );
  }

  // 立法投票模块26的代表投票调用，调用索引为1。 SCALE顺序：模块26、调用1、小端u128提案编号、投票人岗位码和赞成与否。
  // LegislationVote(26) / cast_representative_vote(1)
  // SCALE: [26][1][proposal_id:u128_le][voter_role_code:RoleCode][approve]
  static DecodedPayload? _decodeCastRepresentativeVote(Uint8List bytes) {
    if (bytes.length < 21) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    final roleRead = _readRoleCode(bytes, 18);
    if (roleRead == null || roleRead.$2 >= bytes.length) {
      return null;
    }
    final approveByte = bytes[roleRead.$2];
    if (approveByte > 1) {
      return null;
    }
    final approve = approveByte == 1;
    final callEnd = roleRead.$2 + 1;
    if (!_hasValidSigningTail(bytes, callEnd)) {
      return null;
    }
    final voteText = approve ? _text("赞成") : _text("反对");
    return DecodedPayload(
      action: 'cast_representative_vote',
      summary: _text("代表机构表决 立法提案 #{arg0}：{arg1}", [
        (proposalId).toString(),
        (voteText).toString(),
      ]),
      fields: {
        'proposal_id': proposalId.toString(),
        'voter_role_code': roleRead.$1,
        'approve': approve.toString(),
      },
    );
  }

  // 立法投票模块26的公民公投调用，调用索引为2。 SCALE顺序：模块26、调用2、小端u128提案编号和布尔型赞成标记。
  // LegislationVote(26) / cast_referendum_vote(2)
  // SCALE: [26][2][proposal_id:u128_le][approve:bool]
  static DecodedPayload? _decodeCastLegislationReferendum(Uint8List bytes) {
    if (bytes.length < 19 || !_hasValidSigningTail(bytes, 19)) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    final approveByte = bytes[18];
    if (approveByte > 1) {
      return null;
    }
    final approve = approveByte == 1;
    final voteText = approve ? _text("赞成") : _text("反对");

    return DecodedPayload(
      action: 'cast_referendum_vote',
      summary: _text("特别案公投 立法提案 #{arg0}：{arg1}", [
        (proposalId).toString(),
        (voteText).toString(),
      ]),
      fields: {
        'proposal_id': proposalId.toString(),
        'approve': approve.toString(),
      },
    );
  }

  // Identity 公民同意授权，即钱包签名覆盖的完整字节。 / Identity citizens agree to authorize, that is, the full byte covered by the wallet signature.
  // SCALE: CitizenIdentityAuthorization {
  //   genesis_hash: [u8; 32],
  //   payload: VotingIdentityPayload | CandidateIdentityPayload,
  //   expected_identity_version: u64,
  //   expires_at: u64
  // }
  static DecodedPayload? _decodeCitizenIdentityPayload(Uint8List bytes) {
    const genesisHashLen = 32;
    const trailerLen = 16; // expected_identity_version(8) + expires_at(8)
    if (bytes.length <= genesisHashLen + trailerLen) {
      return null;
    }

    final innerEnd = bytes.length - trailerLen;
    final genesisHash = _bytesToLowerHex(
      Uint8List.sublistView(bytes, 0, genesisHashLen),
    );
    final identityVersion = _readU64Le(bytes, innerEnd);
    final expiresAt = _readU64Le(bytes, innerEnd + 8);
    final authorizationFields = <String, String>{
      'genesis_hash': genesisHash,
      'expected_identity_version': identityVersion.toString(),
      'authorization_expires_at': expiresAt.toString(),
    };

    final candidate = _readCandidateIdentityPayload(bytes, genesisHashLen);
    if (candidate != null && candidate.next == innerEnd) {
      return DecodedPayload(
        action: 'citizen_candidate_identity',
        summary: _text("确认公民参选身份上链：{arg0}", [(candidate.cidNumber).toString()]),
        fields: <String, String>{...candidate.fields, ...authorizationFields},
        reviewFields: <String, String>{
          ...candidate.reviewFields,
          '授权有效期至': _formatUnixSeconds(expiresAt),
        },
      );
    }
    final payload = _readVotingIdentityPayload(bytes, genesisHashLen);
    if (payload == null || payload.next != innerEnd) {
      return null;
    }
    return DecodedPayload(
      action: 'citizen_identity',
      summary: _text("确认公民身份上链：{arg0}", [(payload.cidNumber).toString()]),
      fields: <String, String>{...payload.fields, ...authorizationFields},
      reviewFields: <String, String>{
        ...payload.reviewFields,
        '授权有效期至': _formatUnixSeconds(expiresAt),
      },
    );
  }

  // 身份模块10的登记投票身份调用，调用索引为0。 SCALE顺序：模块10、调用0、操作人CID、操作人岗位码、投票身份载荷，以及字节向量形式的公民签名。
  // Identity(10) / register_voting_identity(0)
  // SCALE: [10][0][actor_cid_number:CidNumber][actor_role_code:RoleCode]
  //        [VotingIdentityPayload][citizen_signature:Vec]。
  static DecodedPayload? _decodeRegisterVotingIdentity(Uint8List bytes) {
    return _decodeVotingIdentityCall(
      bytes,
      action: 'register_voting_identity',
      summaryPrefix: '注册公民链上身份',
    );
  }

  static DecodedPayload? _decodeUpdateVotingIdentity(Uint8List bytes) {
    return _decodeVotingIdentityCall(
      bytes,
      action: 'update_voting_identity',
      summaryPrefix: '更新公民链上身份',
    );
  }

  static DecodedPayload? _decodeVotingIdentityCall(
    Uint8List bytes, {
    required String action,
    required String summaryPrefix,
  }) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    final payload = _readVotingIdentityPayload(bytes, offset);
    if (payload == null) {
      return null;
    }
    offset = payload.next;

    // 防重放两标量紧跟 payload：expected_identity_version(8) + expires_at(8)。 / Anti-replay two scalars closely follow payload: expected_identity_version(8) + expires_at(8).
    if (offset + 16 > bytes.length) {
      return null;
    }
    final identityVersion = _readU64Le(bytes, offset);
    final expiresAt = _readU64Le(bytes, offset + 8);
    offset += 16;

    final (signatureLen, signatureLenSize) = _decodeCompactU32(bytes, offset);
    if (signatureLenSize == 0 || signatureLen != 64) {
      return null;
    }
    offset += signatureLenSize;
    if (offset + signatureLen > bytes.length) {
      return null;
    }
    offset += signatureLen;
    if (!_hasCallDataEnd(bytes, offset)) {
      return null;
    }

    return DecodedPayload(
      action: action,
      summary: '$summaryPrefix：${payload.cidNumber}',
      fields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        ...payload.fields,
        'expected_identity_version': identityVersion.toString(),
        'authorization_expires_at': expiresAt.toString(),
        'citizen_signature_len': signatureLen.toString(),
      },
      reviewFields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        ...payload.reviewFields,
        '授权有效期至': _formatUnixSeconds(expiresAt),
      },
    );
  }

  // 身份模块10的升级竞选身份调用，调用索引为1。 SCALE顺序：模块10、调用1、操作人CID、操作人岗位码、竞选身份载荷，以及字节向量形式的公民签名。
  // Identity(10) / upgrade_to_candidate_identity(1)
  // SCALE: [10][1][actor_cid_number:CidNumber][actor_role_code:RoleCode]
  //        [CandidateIdentityPayload][citizen_signature:Vec]。
  static DecodedPayload? _decodeUpgradeToCandidateIdentity(Uint8List bytes) {
    return _decodeCandidateIdentityCall(
      bytes,
      action: 'upgrade_to_candidate_identity',
      summaryPrefix: '注册公民参选身份',
    );
  }

  static DecodedPayload? _decodeUpdateCandidateIdentity(Uint8List bytes) {
    return _decodeCandidateIdentityCall(
      bytes,
      action: 'update_candidate_identity',
      summaryPrefix: '更新公民参选身份',
    );
  }

  static DecodedPayload? _decodeCandidateIdentityCall(
    Uint8List bytes, {
    required String action,
    required String summaryPrefix,
  }) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    final payload = _readCandidateIdentityPayload(bytes, offset);
    if (payload == null) {
      return null;
    }
    offset = payload.next;

    // 防重放两标量紧跟 payload：expected_identity_version(8) + expires_at(8)。 / Anti-replay two scalars closely follow payload: expected_identity_version(8) + expires_at(8).
    if (offset + 16 > bytes.length) {
      return null;
    }
    final identityVersion = _readU64Le(bytes, offset);
    final expiresAt = _readU64Le(bytes, offset + 8);
    offset += 16;

    final (signatureLen, signatureLenSize) = _decodeCompactU32(bytes, offset);
    if (signatureLenSize == 0 || signatureLen != 64) {
      return null;
    }
    offset += signatureLenSize;
    if (offset + signatureLen > bytes.length) {
      return null;
    }
    offset += signatureLen;
    if (!_hasCallDataEnd(bytes, offset)) {
      return null;
    }

    return DecodedPayload(
      action: action,
      summary: '$summaryPrefix：${payload.cidNumber}',
      fields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        ...payload.fields,
        'expected_identity_version': identityVersion.toString(),
        'authorization_expires_at': expiresAt.toString(),
        'citizen_signature_len': signatureLen.toString(),
      },
      reviewFields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        ...payload.reviewFields,
        '授权有效期至': _formatUnixSeconds(expiresAt),
      },
    );
  }

  // Identity(10) / revoke_identity(4)
  // SCALE:actor_cid_number + actor_role_code + 被吊销的公民 cid_number。 / SCALE: actor_cid_number + actor_role_code + revoked citizen cid_number.
  static DecodedPayload? _decodeRevokeIdentity(Uint8List bytes) {
    final actorRead = _readCidNumber(bytes, 2);
    if (actorRead == null) {
      return null;
    }
    final roleRead = _readRoleCode(bytes, actorRead.$2);
    if (roleRead == null) {
      return null;
    }
    final cidRead = _readCidNumber(bytes, roleRead.$2);
    if (cidRead == null || !_hasCallDataEnd(bytes, cidRead.$2)) {
      return null;
    }
    return DecodedPayload(
      action: 'revoke_identity',
      summary: _text("吊销公民链上身份：{arg0}", [(cidRead.$1).toString()]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'cid_number': cidRead.$1,
      },
    );
  }

  /// 主账户签署外层交易，两副账户签署完整绑定名单。 / The main account signs the transaction, and both backups sign the full binding.
  static DecodedPayload? _decodeBindCall(Uint8List bytes, {required bool existing}) {
    final cid = _readCidNumber(bytes, 2);
    if (cid == null || !_isAnonymousCid(cid.$1) ||
        bytes[2] != (cid.$1.length << 2) ||
        (!existing && !_validSelfOccupyChecksum(cid.$1))) { return null; }
    var offset = cid.$2;
    if (offset + 64 + 8 + (existing ? 8 : 0) > bytes.length) return null;
    final first = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final second = _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64));
    if (first == second) return null;
    offset += 64;
    final revision = existing ? _readUnsignedU64(bytes, offset) : BigInt.zero;
    if (existing && !_validRebindRevision(revision)) return null;
    if (existing) offset += 8;
    final expiry = _readUnsignedU64(bytes, offset);
    final end = _readProofs(bytes, offset + 8, 2);
    if (expiry == BigInt.zero || end == null || !_hasValidSigningTail(bytes, end)) return null;
    return DecodedPayload(
      action: existing ? 'bind_backups' : 'self_occupy_cid',
      summary: existing ? '绑定两个副账户' : '注册公民 CID',
      fields: {
        'cid_number': cid.$1,
        'backup_accounts': '$first / $second',
        'expected_binding_revision': revision.toString(),
        'expires_at': expiry.toString(),
      },
    );
  }

  static int? _readProofs(Uint8List bytes, int offset, int count) {
    for (var index = 0; index < count; index++) {
      if (offset >= bytes.length) return null;
      final (length, size) = _decodeCompactU32(bytes, offset);
      if (size != 2 || (length != 64 && length != 5261)) return null;
      offset += size + length;
      if (offset > bytes.length) return null;
    }
    return offset;
  }

  static DecodedPayload? _decodeBindingConsent(Uint8List bytes) {
    final cid = _readCidNumber(bytes, 32);
    if (cid == null || !_isAnonymousCid(cid.$1) ||
        bytes[32] != (cid.$1.length << 2)) { return null; }
    final offset = cid.$2;
    if (offset + 112 != bytes.length) return null;
    final accounts = [for (var index = 0; index < 3; index++)
      _bytesToLowerHex(bytes.sublist(offset + index * 32, offset + (index + 1) * 32))];
    if (accounts.toSet().length != 3) return null;
    final revision = _readUnsignedU64(bytes, offset + 96);
    final expiry = _readUnsignedU64(bytes, offset + 104);
    if (expiry == BigInt.zero || (revision != BigInt.zero && !_validRebindRevision(revision))) return null;
    return DecodedPayload(
      action: 'citizen_occupy',
      summary: revision == BigInt.zero ? '注册公民 CID 钱包授权' : '绑定副账户授权',
      fields: {
        'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
        'cid_number': cid.$1,
        'account_id': accounts.first,
        'backup_accounts': accounts.skip(1).join(' / '),
        'expected_binding_revision': revision.toString(),
        'expires_at': expiry.toString(),
      },
    );
  }

  static DecodedPayload? _decodeRegistrarConsent(Uint8List bytes) {
    final cid = _readCidNumber(bytes, 32);
    if (cid == null || !_isAnonymousCid(cid.$1) ||
        bytes[32] != (cid.$1.length << 2)) { return null; }
    final offset = cid.$2;
    if (offset + 81 != bytes.length || bytes[offset] > 2) return null;
    final current = _bytesToLowerHex(bytes.sublist(offset + 1, offset + 33));
    final target = _bytesToLowerHex(bytes.sublist(offset + 33, offset + 65));
    final revision = _readUnsignedU64(bytes, offset + 65);
    final expiry = _readUnsignedU64(bytes, offset + 73);
    if (current == target || !_validRebindRevision(revision) || expiry == BigInt.zero) return null;
    return DecodedPayload(
      action: 'citizen_rebind', summary: '注册局换绑钱包授权',
      fields: {
        'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
        'cid_number': cid.$1,
        'slot': '${bytes[offset] + 1}',
        'current_account_id': current,
        'new_account_id': target,
        'expected_binding_revision': revision.toString(),
        'expires_at': expiry.toString(),
      },
    );
  }

  static DecodedPayload? _decodeCidRebind(Uint8List bytes) {
    if (bytes.length < 34 || (bytes.first != 1 && bytes.first != 2)) return null;
    final cid = _readCidNumber(bytes, 33);
    if (cid == null || !_isAnonymousCid(cid.$1) ||
        bytes[33] != (cid.$1.length << 2)) { return null; }
    var offset = cid.$2;
    if (offset + 73 != bytes.length || bytes[offset] > 2) return null;
    final slot = bytes[offset++];
    final current = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final target = _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64));
    final revision = _readUnsignedU64(bytes, offset + 64);
    if (current == target || !_validRebindRevision(revision)) return null;
    final dual = bytes.first == 2;
    final review = {
      'genesis_hash': _bytesToLowerHex(bytes.sublist(1, 33)),
      'cid_number': cid.$1,
      'slot': '${slot + 1}',
      'current_account_id': current,
      'new_account_id': target,
      'expected_binding_revision': revision.toString(),
    };
    return DecodedPayload(
      action: 'cid_rebind',
      summary: dual ? '双签更换授权' : '自签更换授权',
      fields: {...review, 'mode': dual ? 'dual' : 'self'},
      reviewFields: review,
    );
  }

  static DecodedPayload? _decodeSelfRebindCidAccountId(Uint8List bytes, {required bool dual}) {
    final cid = _readCidNumber(bytes, 2);
    if (cid == null || !_isAnonymousCid(cid.$1) ||
        bytes[2] != (cid.$1.length << 2)) { return null; }
    var offset = cid.$2;
    if (offset + (dual ? 41 : 9) >= bytes.length || bytes[offset] > 2) return null;
    final slot = bytes[offset++];
    final target = dual ? _bytesToLowerHex(bytes.sublist(offset, offset + 32)) : null;
    if (dual) offset += 32;
    final revision = _readUnsignedU64(bytes, offset);
    if (!_validRebindRevision(revision)) return null;
    final end = _readProofs(bytes, offset + 8, 1);
    if (end == null || !_hasValidSigningTail(bytes, end)) return null;
    return DecodedPayload(
      action: dual ? 'dual_rebind_cid_account_id' : 'self_rebind_cid_account_id',
      summary: dual ? '提交双签更换' : '提交自签更换',
      fields: {
        'cid_number': cid.$1,
        'slot': '${slot + 1}',
        'new_account_id': ?target,
        'expected_binding_revision': revision.toString(),
      },
    );
  }

  static bool _isAnonymousCid(String value) =>
      _isStructuredInstitutionCid(value) &&
      RegExp(r'^CN[0-9]{3}-(CTZN|NATP)[0-9]-').hasMatch(value);

  // 保留自助注册的四字符机构码校验位检查。 / Preserve the checksum check for self-registration.
  static bool _validSelfOccupyChecksum(String cid) {
    final parts = cid.split('-');
    final input = '${parts[0]}${parts[1].substring(0, 4)}${parts[2]}${parts[3]}';
    const alphabet = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ';
    var checksum = 0;
    for (var index = 0; index < input.length; index++) {
      checksum += (index + 1) * alphabet.indexOf(input[index]);
    }
    return parts[1][4] == (checksum % 10).toString();
  }

  static BigInt _readUnsignedU64(Uint8List bytes, int offset) {
    var value = BigInt.zero;
    for (var index = offset + 7; index >= offset; index--) {
      value = (value << 8) | BigInt.from(bytes[index]);
    }
    return value;
  }

  static bool _validRebindRevision(BigInt value) =>
      value > BigInt.zero && value < (BigInt.one << 64) - BigInt.one;

  // Identity(10) / occupy_cid(6) · 注册局代办占号。 / Identity(10) / occupy_cid(6) · The registration bureau occupies the account on behalf of you.
  // 内层 citizen_signature 由用户选择的新账户签名，外层 extrinsic 才由注册局管理员签名。 / The inner citizen_signature is signed by the new account selected by the user, and the outer extrinsic is signed by the registry administrator.
  // SCALE: [10][6][actor_cid_number:CidNumber][actor_role_code:RoleCode][cid_number:CidNumber]
  //        [account_id:[u8;32]][expires_at:u64 LE][occupy_signature:Vec<u8>(Compact(64)+64B)]
  // 逐字节对齐链端 runtime/misc/identity/src/lib.rs::occupy_cid(占即绑)。 / Matches runtime/misc/identity/src/lib.rs::occupy_cid byte for byte (claim and bind in one call).
  static DecodedPayload? _decodeOccupyCid(Uint8List bytes) {
    return _decodeOccupyOrRebind(
      bytes,
      action: 'occupy_cid',
      summaryPrefix: '注册局占号绑定',
      isRebind: false,
    );
  }

  // Identity(10) / registrar_rebind_cid(7) · 注册局为 CID 换绑钱包账户。 / Identity (10) / registrar_rebind_cid (7): the registrar rebinds a CID to a wallet account.
  // SCALE:…cid + new_account_id[32] + expected_binding_revision:u64 LE
  //       + expires_at:u64 LE + new_account_signature:Vec。
  // 逐字节对齐链端 runtime/misc/identity/src/lib.rs::registrar_rebind_cid。 / Matches runtime/misc/identity/src/lib.rs::registrar_rebind_cid byte for byte.
  static DecodedPayload? _decodeAdminRebindCidAccountId(Uint8List bytes) {
    return _decodeOccupyOrRebind(
      bytes,
      action: 'admin_rebind_cid_account_id',
      summaryPrefix: '注册局换绑钱包账户',
      isRebind: true,
    );
  }

  /// occupy_cid / admin_rebind_cid_account_id 的公共前缀解码；两者尾部按最终 call 区分。 / The public prefix of occupy_cid / admin_rebind_cid_account_id is decoded; the end of the two is distinguished by the final call.
  static DecodedPayload? _decodeOccupyOrRebind(
    Uint8List bytes, {
    required String action,
    required String summaryPrefix,
    required bool isRebind,
  }) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    final cidRead = _readCidNumber(bytes, offset);
    if (cidRead == null) {
      return null;
    }
    final cidNumber = cidRead.$1;
    offset = cidRead.$2;

    if (offset + (isRebind ? 33 : 96) > bytes.length) {
      return null;
    }
    final slot = isRebind ? bytes[offset++] : 0;
    if (slot > 2) return null;
    final accountId = bytes.sublist(offset, offset + 32);
    offset += 32;
    final backups = !isRebind
        ? [_bytesToLowerHex(bytes.sublist(offset, offset + 32)),
           _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64))]
        : const <String>[];
    if (!isRebind) {
      if ({_bytesToLowerHex(accountId), ...backups}.length != 3) return null;
      offset += 64;
    }

    var expectedBindingRevision = 0;
    if (isRebind) {
      if (offset + 8 > bytes.length) {
        return null;
      }
      expectedBindingRevision = _readU64Le(bytes, offset);
      if (expectedBindingRevision <= 0) {
        return null;
      }
      offset += 8;
    }
    if (offset + 8 > bytes.length) {
      return null;
    }
    final expiresAt = _readU64Le(bytes, offset);
    if (expiresAt <= 0) {
      return null;
    }
    offset += 8;

    // occupy_signature / new_account_signature:BoundedVec = Compact(len=64) ++ 64 字节。 / occupy_signature / new_account_signature:BoundedVec = Compact(len=64) ++ 64 bytes.
    final end = _readProofs(bytes, offset, isRebind ? 1 : 3);
    if (end == null || !_hasCallDataEnd(bytes, end)) {
      return null;
    }

    final accountHex = _bytesToLowerHex(
      accountId,
    ); // 已含 0x 前缀 / Contains 0x prefix
    final accountField = isRebind ? 'new_account_id' : 'account_id';
    return DecodedPayload(
      action: action,
      summary: '$summaryPrefix:$cidNumber',
      fields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'cid_number': cidNumber,
        accountField: accountHex,
        if (isRebind) 'slot': '${slot + 1}',
        if (!isRebind) 'backup_accounts': backups.join(' / '),
        'expected_binding_revision': expectedBindingRevision.toString(),
        'expires_at': expiresAt.toString(),
      },
      reviewFields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'cid_number': cidNumber,
        accountField: accountHex,
        'expected_binding_revision': expectedBindingRevision.toString(),
        'expires_at': expiresAt.toString(),
      },
    );
  }

  // Identity(10) / revoke_cid(8) · 注册局吊销 CID 号(注册局签名)。 / Identity(10) / revoke_cid(8) · Registrar revokes the CID number (registrar's signature).
  // SCALE: [10][8][actor_cid_number:CidNumber][actor_role_code:RoleCode][cid_number:CidNumber]
  // 逐字节对齐链端 runtime/misc/identity/src/lib.rs::revoke_cid。 / Matches runtime/misc/identity/src/lib.rs::revoke_cid byte for byte.
  static DecodedPayload? _decodeRevokeCid(Uint8List bytes) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    final cidRead = _readCidNumber(bytes, offset);
    if (cidRead == null) {
      return null;
    }
    final cidNumber = cidRead.$1;
    offset = cidRead.$2;
    if (!_hasCallDataEnd(bytes, offset)) {
      return null;
    }

    return DecodedPayload(
      action: 'revoke_cid',
      summary: _text("注册局吊销 CID 号:{arg0}", [(cidNumber).toString()]),
      fields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'cid_number': cidNumber,
      },
      reviewFields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'cid_number': cidNumber,
      },
    );
  }

  static ({
    String cidNumber,
    String accountId,
    Map<String, String> fields,
    Map<String, String> reviewFields,
    int next,
  })?
  _readVotingIdentityPayload(Uint8List bytes, int offset) {
    final (cidNumber, afterCid) = _readUtf8Vec(bytes, offset);
    if (cidNumber == null || cidNumber.isEmpty || cidNumber.length > 32) {
      return null;
    }
    offset = afterCid;
    // 投票载荷不含年龄:account_id(32) + valid_from(4) + valid_until(4) + status(1)。 / The voting load does not include age: account_id(32) + valid_from(4) + valid_until(4) + status(1).
    if (offset + 32 + 4 + 4 + 1 > bytes.length) {
      return null;
    }

    final accountIdBytes = bytes.sublist(offset, offset + 32);
    offset += 32;
    final accountId = _bytesToLowerHex(Uint8List.fromList(accountIdBytes));

    final validFrom = _readU32Le(bytes, offset);
    offset += 4;
    final validUntil = _readU32Le(bytes, offset);
    offset += 4;
    if (!_isValidDateInt(validFrom) || !_isValidDateInt(validUntil)) {
      return null;
    }
    if (validUntil < validFrom) {
      return null;
    }

    final status = bytes[offset];
    offset += 1;
    final statusLabel = switch (status) {
      0 => 'NORMAL',
      1 => 'REVOKED',
      _ => null,
    };
    if (statusLabel == null) {
      return null;
    }

    final (provinceCode, afterProvince) = _readUtf8Vec(bytes, offset);
    if (provinceCode == null ||
        provinceCode.isEmpty ||
        provinceCode.length > 16) {
      return null;
    }
    offset = afterProvince;
    final (cityCode, afterCity) = _readUtf8Vec(bytes, offset);
    if (cityCode == null || cityCode.isEmpty || cityCode.length > 16) {
      return null;
    }
    offset = afterCity;
    final (townCode, afterTown) = _readUtf8Vec(bytes, offset);
    if (townCode == null || townCode.isEmpty || townCode.length > 16) {
      return null;
    }
    offset = afterTown;

    final validRange = _text("{arg0} 至 {arg1}", [
      (_formatDateInt(validFrom)).toString(),
      (_formatDateInt(validUntil)).toString(),
    ]);
    final residence = '$provinceCode / $cityCode / $townCode';
    return (
      cidNumber: cidNumber,
      accountId: accountId,
      next: offset,
      fields: <String, String>{
        'cid_number': cidNumber,
        'account_id': accountId,
        'valid_from': validFrom.toString(),
        'valid_until': validUntil.toString(),
        'citizen_status': statusLabel,
        'residence_province_code': provinceCode,
        'residence_city_code': cityCode,
        'residence_town_code': townCode,
      },
      reviewFields: <String, String>{
        'cid_number': cidNumber,
        'account_id': accountId,
        'valid_range': validRange,
        'citizen_status': statusLabel == 'NORMAL' ? _text("正常") : _text("注销"),
        'residence': residence,
      },
    );
  }

  static ({
    String cidNumber,
    String accountId,
    Map<String, String> fields,
    Map<String, String> reviewFields,
    int next,
  })?
  _readCandidateIdentityPayload(Uint8List bytes, int offset) {
    final voting = _readVotingIdentityPayload(bytes, offset);
    if (voting == null) {
      return null;
    }
    offset = voting.next;

    final (birthProvinceCode, afterBirthProvince) = _readUtf8Vec(bytes, offset);
    if (birthProvinceCode == null ||
        birthProvinceCode.isEmpty ||
        birthProvinceCode.length > 16) {
      return null;
    }
    offset = afterBirthProvince;
    final (birthCityCode, afterBirthCity) = _readUtf8Vec(bytes, offset);
    if (birthCityCode == null ||
        birthCityCode.isEmpty ||
        birthCityCode.length > 16) {
      return null;
    }
    offset = afterBirthCity;
    final (birthTownCode, afterBirthTown) = _readUtf8Vec(bytes, offset);
    if (birthTownCode == null ||
        birthTownCode.isEmpty ||
        birthTownCode.length > 16) {
      return null;
    }
    offset = afterBirthTown;
    final (familyName, afterFamilyName) = _readUtf8Vec(bytes, offset);
    if (familyName == null || familyName.isEmpty || familyName.length > 128) {
      return null;
    }
    offset = afterFamilyName;
    final (givenName, afterGivenName) = _readUtf8Vec(bytes, offset);
    if (givenName == null || givenName.isEmpty || givenName.length > 128) {
      return null;
    }
    offset = afterGivenName;
    if (offset >= bytes.length) {
      return null;
    }
    final sex = bytes[offset];
    offset += 1;
    final sexLabel = switch (sex) {
      0 => _text("男"),
      1 => _text("女"),
      _ => null,
    };
    if (sexLabel == null) {
      return null;
    }

    // birth_date: u32 YYYYMMDD(LE),CandidateIdentityPayload 末字段。 / birth_date: u32 YYYYMMDD(LE), CandidateIdentityPayload last field.
    if (offset + 4 > bytes.length) {
      return null;
    }
    final birthDate = _readU32Le(bytes, offset);
    offset += 4;
    if (!_isValidDateInt(birthDate)) {
      return null;
    }

    final birthPlace = '$birthProvinceCode / $birthCityCode / $birthTownCode';
    return (
      cidNumber: voting.cidNumber,
      accountId: voting.accountId,
      next: offset,
      fields: <String, String>{
        ...voting.fields,
        'birth_province_code': birthProvinceCode,
        'birth_city_code': birthCityCode,
        'birth_town_code': birthTownCode,
        'family_name': familyName,
        'given_name': givenName,
        'citizen_sex': sex.toString(),
        'birth_date': birthDate.toString(),
      },
      reviewFields: <String, String>{
        'identity_level': '参选身份',
        ...voting.reviewFields,
        'birth_place': birthPlace,
        'family_name': familyName,
        'given_name': givenName,
        'citizen_sex': sexLabel,
        'birth_date': _formatDateInt(birthDate),
      },
    );
  }

  // 通用:只取 proposal_id: u128_le 的引擎重试/取消类 call。 / General: Only take the engine retry/cancel class call with proposal_id: u128_le.
  //
  // 链端若干引擎重试/取消调用签名完全一致: / Several engines on the chain side retry/cancel the call signatures are exactly the same:
  //     pub fn <name>(origin, proposal_id: u128) -> DispatchResult
  // SCALE 编码恒为 `[pallet_idx][call_idx][proposal_id:u128_le]` = 18 bytes。 / SCALE encoding is always `[pallet_idx][call_idx][proposal_id:u128_le]` = 18 bytes.
  //
  // 所有这类 call 由扫码端从 payload 解出 proposal_id,再按 QR 动作码确认场景。 / All such calls are solved by the scanning end to solve the proposal_id from the payload, and then confirm the scene according to the QR action code.
  static DecodedPayload? _decodeProposalIdOnly(
    Uint8List bytes, {
    required String action,
    required String summaryTemplate,
  }) {
    // call_data: 2 + 16 = 18
    if (bytes.length < 18 || !_hasValidSigningTail(bytes, 18)) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    return DecodedPayload(
      action: action,
      summary: summaryTemplate.replaceAll('{id}', proposalId.toString()),
      fields: {'proposal_id': proposalId.toString()},
    );
  }

  // Offchain(19) / bind_clearing_bank(30), switch_bank(33)
  // 格式：[19][call][InstitutionCidNumber]。 / Format: [19][call][InstitutionCidNumber].
  static DecodedPayload? _decodeInstitutionCidCall(
    Uint8List bytes, {
    required String action,
    required String summaryPrefix,
    required String fieldKey,
  }) {
    final cidRead = _readCidNumber(bytes, 2);
    if (cidRead == null || !_hasValidSigningTail(bytes, cidRead.$2)) {
      return null;
    }
    return DecodedPayload(
      action: action,
      summary: '$summaryPrefix ${cidRead.$1}',
      fields: {fieldKey: cidRead.$1},
    );
  }

  // 链下交易模块19的存入和提取调用，索引分别为31和32。 / Offchain(19) / deposit(31), withdraw(32)
  // 格式：[19][call][Compact<u128> amount] / Format: [19][call][Compact<u128> amount]
  static DecodedPayload? _decodeAmountOnlyCall(
    Uint8List bytes, {
    required String action,
    required String summaryPrefix,
  }) {
    if (bytes.length < 3) {
      return null;
    }
    final (amountFen, size) = _decodeCompactBigInt(bytes, 2);
    if (amountFen == null || size == 0) {
      return null;
    }
    if (!_hasValidSigningTail(bytes, 2 + size)) {
      return null;
    }
    final amountYuan = _fenToYuan(amountFen);
    return DecodedPayload(
      action: action,
      summary: '$summaryPrefix $amountYuan $_unit',
      fields: {'amount_yuan': '$amountYuan $_unit'},
    );
  }

  // Offchain(19) / register_clearing_bank(50)
  // 格式：[19][50][actor_cid_number][actor_role_code][peer_id][rpc_domain][u16 rpc_port] / Format: [19][50][actor_cid_number][actor_role_code][peer_id][rpc_domain][u16 rpc_port]
  static DecodedPayload? _decodeRegisterClearingBank(Uint8List bytes) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    final (peerId, peerNext) = _readUtf8Vec(bytes, offset);
    if (peerId == null) {
      return null;
    }
    offset = peerNext;
    final (rpcDomain, domainNext) = _readUtf8Vec(bytes, offset);
    if (rpcDomain == null) {
      return null;
    }
    offset = domainNext;
    if (offset + 2 > bytes.length) {
      return null;
    }
    final rpcPort = bytes[offset] | (bytes[offset + 1] << 8);
    if (!_hasValidSigningTail(bytes, offset + 2)) {
      return null;
    }

    return DecodedPayload(
      action: 'register_clearing_bank',
      summary: _text("声明清算行节点 {arg0} @ {arg1}:{arg2}", [
        (actorRead.$1).toString(),
        (rpcDomain).toString(),
        (rpcPort).toString(),
      ]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'peer_id': peerId,
        'rpc_domain': rpcDomain,
        'rpc_port': rpcPort.toString(),
      },
    );
  }

  // Offchain(19) / update_clearing_bank_endpoint(51)
  // 格式：[19][51][actor_cid_number][actor_role_code][new_domain][u16 new_port] / Format: [19][51][actor_cid_number][actor_role_code][new_domain][u16 new_port]
  static DecodedPayload? _decodeUpdateClearingBankEndpoint(Uint8List bytes) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    final (newDomain, domainNext) = _readUtf8Vec(bytes, offset);
    if (newDomain == null) {
      return null;
    }
    offset = domainNext;
    if (offset + 2 > bytes.length) {
      return null;
    }
    final newPort = bytes[offset] | (bytes[offset + 1] << 8);
    if (!_hasValidSigningTail(bytes, offset + 2)) {
      return null;
    }

    return DecodedPayload(
      action: 'update_clearing_bank_endpoint',
      summary: _text("更新清算行 {arg0} 端点 → {arg1}:{arg2}", [
        (actorRead.$1).toString(),
        (newDomain).toString(),
        (newPort).toString(),
      ]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'new_domain': newDomain,
        'new_port': newPort.toString(),
      },
    );
  }

  // Offchain(19) / unregister_clearing_bank(52)
  // 格式：[19][52][actor_cid_number][actor_role_code] / Format: [19][52][actor_cid_number][actor_role_code]
  static DecodedPayload? _decodeUnregisterClearingBank(Uint8List bytes) {
    final actorRead = _readCidNumber(bytes, 2);
    if (actorRead == null) {
      return null;
    }
    final roleRead = _readRoleCode(bytes, actorRead.$2);
    if (roleRead == null || !_hasValidSigningTail(bytes, roleRead.$2)) {
      return null;
    }
    return DecodedPayload(
      action: 'unregister_clearing_bank',
      summary: _text("注销清算行节点 {arg0}", [(actorRead.$1).toString()]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
      },
    );
  }

  // 链下交易模块19的二级费率提案，调用索引为40。 SCALE顺序：操作人CID、操作人岗位码、机构账户和u32新费率（基点）。
  // Offchain(19) / propose_l2_fee_rate(40)
  // SCALE:actor_cid_number + actor_role_code + institution_account_id
  // + new_rate_bp:u32。
  static DecodedPayload? _decodeProposeL2FeeRate(Uint8List bytes) {
    final actorRead = _readCidNumber(bytes, 2);
    if (actorRead == null) {
      return null;
    }
    var offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (offset + 32 + 4 > bytes.length) {
      return null;
    }
    final institutionAccount = bytes.sublist(offset, offset + 32);
    offset += 32;
    final newRateBp = _readU32Le(bytes, offset);
    offset += 4;
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: 'propose_l2_fee_rate',
      summary: _text("清算行 {arg0} 提案调整链下费率为 {arg1} BP", [
        (actorRead.$1).toString(),
        (newRateBp).toString(),
      ]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'institution_account_id': _bytesToLowerHex(
          Uint8List.fromList(institutionAccount),
        ),
        'new_rate_bp': newRateBp.toString(),
      },
    );
  }

  // Address(33) / call 0..=4。所有调用以 actor CID + 岗位码开头。 / Address (33) / call 0..=4. Every call starts with the actor CID and role code.
  static DecodedPayload? _decodeAddressRegistryCall(
    Uint8List bytes,
    int callIndex,
  ) {
    var offset = 2;
    final actorRead = _readCidNumber(bytes, offset);
    if (actorRead == null) {
      return null;
    }
    offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (callIndex == PalletRegistry.setAddressCatalogVersionCall) {
      final (catalogVersion, afterVersion) = _readUtf8Vec(bytes, offset);
      if (catalogVersion == null || catalogVersion.isEmpty) {
        return null;
      }
      offset = afterVersion;
      if (offset + 32 > bytes.length) {
        return null;
      }
      final catalogHash = bytes.sublist(offset, offset + 32);
      offset += 32;
      if (!_hasValidSigningTail(bytes, offset)) {
        return null;
      }
      return DecodedPayload(
        action: 'set_address_catalog_version',
        summary: _text("设置地址库版本 {arg0}", [(catalogVersion).toString()]),
        fields: {
          'actor_cid_number': actorRead.$1,
          'actor_role_code': roleRead.$1,
          'catalog_version': catalogVersion,
          'catalog_hash': _bytesToLowerHex(catalogHash),
        },
      );
    }

    final fieldNames = switch (callIndex) {
      PalletRegistry.setAddressNameCall => const [
        'province_code',
        'city_code',
        'town_code',
        'address_name_code',
        'address_name',
      ],
      PalletRegistry.removeAddressNameCall => const [
        'province_code',
        'city_code',
        'town_code',
        'address_name_code',
      ],
      PalletRegistry.setAddressCall ||
      PalletRegistry.removeAddressCall => const [
        'province_code',
        'city_code',
        'town_code',
        'address_name_code',
        'address_local_no',
        'address_detail',
      ],
      _ => null,
    };
    if (fieldNames == null) {
      return null;
    }
    final fields = <String, String>{
      'actor_cid_number': actorRead.$1,
      'actor_role_code': roleRead.$1,
    };
    for (final fieldName in fieldNames) {
      final (value, next) = _readUtf8Vec(bytes, offset);
      if (value == null) {
        return null;
      }
      final canBeEmpty =
          fieldName == 'address_local_no' || fieldName == 'address_detail';
      if (!canBeEmpty && value.isEmpty) {
        return null;
      }
      fields[fieldName] = value;
      offset = next;
    }
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final action = switch (callIndex) {
      PalletRegistry.setAddressNameCall => 'set_address_name',
      PalletRegistry.removeAddressNameCall => 'remove_address_name',
      PalletRegistry.setAddressCall => 'set_address',
      PalletRegistry.removeAddressCall => 'remove_address',
      _ => '',
    };
    final actionText = switch (callIndex) {
      PalletRegistry.setAddressNameCall => '设置地址名称',
      PalletRegistry.removeAddressNameCall => '删除地址名称',
      PalletRegistry.setAddressCall => _text("设置完整地址"),
      PalletRegistry.removeAddressCall => _text("删除完整地址"),
      _ => '',
    };
    return DecodedPayload(
      action: action,
      summary:
          '$actionText ${fields['province_code']}/${fields['city_code']}/${fields['town_code']}',
      fields: fields,
    );
  }

  // 广场模块34的发帖调用，调用索引为0。 SCALE顺序：帖子编号、u8帖子类型、32字节内容哈希和存储回执编号。
  // Square(34) / publish_post(0)
  // SCALE:post_id + post_type:u8 + content_hash:[u8;32] + storage_receipt_id。
  static DecodedPayload? _decodePublishPost(Uint8List bytes) {
    final postIdRead = _readStrictBoundedUtf8(bytes, 2, maxLength: 64);
    if (postIdRead == null || postIdRead.$1.isEmpty) {
      return null;
    }
    var offset = postIdRead.$2;
    if (offset + 1 + 32 > bytes.length) {
      return null;
    }
    final postType = switch (bytes[offset++]) {
      0 => _text("公文"),
      1 => _text("文章"),
      2 => _text("视频"),
      _ => null,
    };
    if (postType == null) {
      return null;
    }
    final contentHash = Uint8List.sublistView(bytes, offset, offset + 32);
    if (contentHash.every((byte) => byte == 0)) {
      return null;
    }
    offset += 32;
    final receiptRead = _readStrictBoundedUtf8(bytes, offset, maxLength: 96);
    if (receiptRead == null || receiptRead.$1.isEmpty) {
      return null;
    }
    if (!_hasValidSigningTail(bytes, receiptRead.$2)) {
      return null;
    }
    final contentHashHex = _bytesToLowerHex(contentHash);
    return DecodedPayload(
      action: 'publish_post',
      summary: _text("发布{arg0} {arg1}", [
        (postType).toString(),
        (postIdRead.$1).toString(),
      ]),
      fields: {
        'post_id': postIdRead.$1,
        'post_type': postType,
        'content_hash': contentHashHex,
        'storage_receipt_id': receiptRead.$1,
      },
    );
  }

  // Square(34) / subscribe(1) / change_subscription_plan(4)
  // SCALE:issuer + plan + expected_price_fen:u128。issuer 与 plan 必须同类。 / SCALE:issuer + plan + expected_price_fen:u128. Issuer and plan must be the same.
  static DecodedPayload? _decodeSubscriptionChange(
    Uint8List bytes, {
    required String action,
    required String actionText,
  }) {
    if (bytes.length <= 2) {
      return null;
    }
    var offset = 2;
    final issuerTag = bytes[offset++];
    String issuer;
    String? creatorCidNumber;
    if (issuerTag == 0) {
      issuer = _text("平台");
    } else if (issuerTag == 1) {
      final cidRead = _readStrictBoundedUtf8(bytes, offset, maxLength: 32);
      if (cidRead == null || cidRead.$1.isEmpty) {
        return null;
      }
      creatorCidNumber = cidRead.$1;
      issuer = _text("创作者 {arg0}", [(creatorCidNumber).toString()]);
      offset = cidRead.$2;
    } else {
      return null;
    }
    if (offset >= bytes.length) {
      return null;
    }
    final planTag = bytes[offset++];
    final fields = <String, String>{'issuer': issuer};
    String planText;
    if (issuerTag == 0 && planTag == 0) {
      if (offset >= bytes.length) {
        return null;
      }
      final membershipLevel = switch (bytes[offset++]) {
        0 => _text("自由会员"),
        1 => _text("民主会员"),
        2 => _text("薪火会员"),
        _ => null,
      };
      if (membershipLevel == null) {
        return null;
      }
      fields['membership_level'] = membershipLevel;
      planText = membershipLevel;
    } else if (issuerTag == 1 && planTag == 1) {
      final tierRead = _readStrictBoundedUtf8(bytes, offset, maxLength: 32);
      if (tierRead == null || !_isValidTierId(tierRead.$1)) {
        return null;
      }
      offset = tierRead.$2;
      if (offset >= bytes.length) {
        return null;
      }
      final billingPeriod = _billingPeriodLabel(bytes[offset++]);
      if (billingPeriod == null) {
        return null;
      }
      fields['tier_id'] = tierRead.$1;
      fields['billing_period'] = billingPeriod;
      planText = '${tierRead.$1}（$billingPeriod）';
    } else {
      return null;
    }
    if (offset + 16 > bytes.length) {
      return null;
    }
    final expectedPriceFen = _readU128Le(bytes, offset);
    offset += 16;
    if (expectedPriceFen <= BigInt.zero ||
        !_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final priceText = _text("{arg0} {arg1}（{arg2} 分）", [
      (_fenToYuan(expectedPriceFen)).toString(),
      (_unit).toString(),
      (expectedPriceFen).toString(),
    ]);
    fields['expected_price_fen'] = priceText;
    return DecodedPayload(
      action: action,
      summary: '$actionText$issuer$planText：$priceText',
      fields: fields,
    );
  }

  // Square(34) / cancel(2) 只解码收款主体。 / Square(34) / cancel(2) Only decode the main body of the collection.
  static DecodedPayload? _decodeCancelSubscription(Uint8List bytes) {
    if (bytes.length <= 2) {
      return null;
    }
    var offset = 2;
    final issuerTag = bytes[offset++];
    String issuer;
    if (issuerTag == 0) {
      issuer = _text("平台");
    } else if (issuerTag == 1) {
      final cidRead = _readStrictBoundedUtf8(bytes, offset, maxLength: 32);
      if (cidRead == null || cidRead.$1.isEmpty) {
        return null;
      }
      issuer = _text("创作者 {arg0}", [(cidRead.$1).toString()]);
      offset = cidRead.$2;
    } else {
      return null;
    }
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    return DecodedPayload(
      action: 'cancel',
      summary: _text("取消{arg0}订阅并停止后续自动扣款", [(issuer).toString()]),
      fields: {'issuer': issuer},
    );
  }

  // Square(34) / set_creator_plans(3)
  // SCALE:Vec<CreatorTierInput>，冷签端必须完整解码每个档位和所有价格。 / SCALE:Vec<CreatorTierInput>, the cold signature terminal must completely decode each gear and all prices.
  static DecodedPayload? _decodeSetCreatorPlans(Uint8List bytes) {
    final (tierCount, countSize) = _decodeCompactU32(bytes, 2);
    if (countSize == 0 || tierCount == 0 || tierCount > 10) {
      return null;
    }
    var offset = 2 + countSize;
    final seenTierIds = <String>{};
    final tierLines = <String>[];
    for (var tierIndex = 0; tierIndex < tierCount; tierIndex++) {
      final tierRead = _readStrictBoundedUtf8(bytes, offset, maxLength: 32);
      if (tierRead == null ||
          !_isValidTierId(tierRead.$1) ||
          !seenTierIds.add(tierRead.$1)) {
        return null;
      }
      offset = tierRead.$2;
      final nameRead = _readStrictBoundedUtf8(bytes, offset, maxLength: 80);
      if (nameRead == null || !_isValidTierName(nameRead.$1)) {
        return null;
      }
      offset = nameRead.$2;
      final (priceCount, priceCountSize) = _decodeCompactU32(bytes, offset);
      if (priceCountSize == 0 || priceCount == 0 || priceCount > 3) {
        return null;
      }
      offset += priceCountSize;
      final seenPeriods = <int>{};
      final priceTexts = <String>[];
      for (var priceIndex = 0; priceIndex < priceCount; priceIndex++) {
        if (offset + 1 + 16 > bytes.length) {
          return null;
        }
        final periodTag = bytes[offset++];
        final period = _billingPeriodLabel(periodTag);
        if (period == null || !seenPeriods.add(periodTag)) {
          return null;
        }
        final priceFen = _readU128Le(bytes, offset);
        offset += 16;
        if (priceFen <= BigInt.zero) {
          return null;
        }
        priceTexts.add(
          _text("{arg0} {arg1} {arg2}（{arg3} 分）", [
            (period).toString(),
            (_fenToYuan(priceFen)).toString(),
            (_unit).toString(),
            (priceFen).toString(),
          ]),
        );
      }
      tierLines.add('${tierRead.$1} / ${nameRead.$1}：${priceTexts.join('、')}');
    }
    if (!_hasValidSigningTail(bytes, offset)) {
      return null;
    }
    final tiers = tierLines.join('\n');
    return DecodedPayload(
      action: 'set_creator_plans',
      summary: _text("设置 {arg0} 个创作者会员档位", [(tierCount).toString()]),
      fields: {'tiers': tiers},
    );
  }

  // 广场模块34的创作者档位名称更新调用，调用索引为6。 / Square(34) / update_creator_tier_name(6)
  static DecodedPayload? _decodeUpdateCreatorTierName(Uint8List bytes) {
    final tierRead = _readStrictBoundedUtf8(bytes, 2, maxLength: 32);
    if (tierRead == null || !_isValidTierId(tierRead.$1)) {
      return null;
    }
    final nameRead = _readStrictBoundedUtf8(bytes, tierRead.$2, maxLength: 80);
    if (nameRead == null ||
        !_isValidTierName(nameRead.$1) ||
        !_hasValidSigningTail(bytes, nameRead.$2)) {
      return null;
    }
    return DecodedPayload(
      action: 'update_creator_tier_name',
      summary: _text("把创作者档位 {arg0} 改名为 {arg1}", [
        (tierRead.$1).toString(),
        (nameRead.$1).toString(),
      ]),
      fields: {'tier_id': tierRead.$1, 'tier_name': nameRead.$1},
    );
  }

  static String? _billingPeriodLabel(int value) => switch (value) {
    0 => _text("月付"),
    1 => _text("季付"),
    2 => _text("年付"),
    _ => null,
  };

  static bool _isValidTierId(String value) =>
      value.isNotEmpty && value.codeUnits.every((unit) => unit <= 0x7f);

  static bool _isValidTierName(String value) {
    final characters = value.runes.toList(growable: false);
    if (characters.isEmpty || characters.length > 20) {
      return false;
    }
    if (value.trim() != value) {
      return false;
    }
    return !characters.any(
      (character) =>
          character < 0x20 || (character >= 0x7f && character <= 0x9f),
    );
  }

  // 广场模块34的平台价格设置提案，调用索引为5。 SCALE顺序：操作人CID、提案人岗位码、u8会员等级和以分计的u128新价格。
  // Square(34) / propose_set_platform_price(5)
  // SCALE:actor_cid_number + proposer_role_code + membership_level:u8 + new_price_fen:u128。
  static DecodedPayload? _decodeProposeSetPlatformPrice(Uint8List bytes) {
    final actorRead = _readCidNumber(bytes, 2);
    if (actorRead == null) {
      return null;
    }
    var offset = actorRead.$2;
    final roleRead = _readRoleCode(bytes, offset);
    if (roleRead == null) {
      return null;
    }
    offset = roleRead.$2;
    if (offset + 1 + 16 > bytes.length) {
      return null;
    }
    final membershipLevel = bytes[offset++];
    final membershipLabel = switch (membershipLevel) {
      0 => _text("自由会员"),
      1 => _text("民主会员"),
      2 => _text("薪火会员"),
      _ => null,
    };
    if (membershipLabel == null) {
      return null;
    }
    final newPriceFen = _readU128Le(bytes, offset);
    offset += 16;
    if (newPriceFen <= BigInt.zero || !_hasCallDataEnd(bytes, offset)) {
      return null;
    }
    final priceText = _text("{arg0} {arg1}（{arg2} 分）", [
      (_fenToYuan(newPriceFen)).toString(),
      (_unit).toString(),
      (newPriceFen).toString(),
    ]);
    return DecodedPayload(
      action: 'propose_set_platform_price',
      summary: _text("由 {arg0} 发起{arg1}调价提案：{arg2}", [
        (actorRead.$1).toString(),
        (membershipLabel).toString(),
        (priceText).toString(),
      ]),
      fields: {
        'actor_cid_number': actorRead.$1,
        'proposer_role_code': roleRead.$1,
        'membership_level': membershipLabel,
        'new_price_fen': priceText,
      },
    );
  }

  // 工具方法 / Tools and methods
  /// SigningPayload 扩展尾固定段:spec_version(4) + tx_version(4) / SigningPayload Extended Tail Fixed Segment: spec_version(4) + tx_version(4)
  /// + genesis_hash(32) + birth_hash(32) + CheckMetadataHash None(1)。
  static const int _signingTailFixedLen = 73;

  /// 从完整 `SigningPayload` 固定尾部读取官方字段。 / Read the official field from the complete `SigningPayload` fixed tail.
  ///
  /// `spec_version` 仅供展示；调用方必须独立校验 [genesisHash] 和 / `spec_version` is for display only; the caller must independently verify [genesisHash] and
  /// [transactionVersion]。返回 null 表示不是完整合法的 immortal 签名尾。 / [transactionVersion]. Returning null means that it is not a complete and legal immortal signature tail.
  static SigningPayloadContext? readSigningPayloadContext(Uint8List bytes) {
    if (bytes.length < 2 + 1 + 1 + 1 + _signingTailFixedLen) {
      return null;
    }
    final fixedStart = bytes.length - _signingTailFixedLen;
    // fixedStart 前一字节是 CheckMetadataHash mode=Disabled。 / The previous byte of fixedStart is CheckMetadataHash mode=Disabled.
    if (fixedStart < 1 || bytes[fixedStart - 1] != 0x00) {
      return null;
    }
    if (bytes[bytes.length - 1] != 0x00) {
      return null;
    }
    final genesisStart = fixedStart + 8;
    for (var index = 0; index < 32; index++) {
      if (bytes[genesisStart + index] != bytes[genesisStart + 32 + index]) {
        return null;
      }
    }
    return SigningPayloadContext(
      genesisHash: _bytesToLowerHex(
        Uint8List.sublistView(bytes, genesisStart, genesisStart + 32),
      ),
      specVersion: _readU32Le(bytes, fixedStart),
      transactionVersion: _readU32Le(bytes, fixedStart + 4),
    );
  }

  /// 校验 call_data 在 [callEnd] 处结束,其后是合法的 SigningPayload 扩展尾。 / Check call_data ends at [callEnd], followed by the legal SigningPayload extension tail.
  ///
  /// QR 的 payload_hex 是完整 SigningPayload,call_data 永远不会顶到末尾; / QR's payload_hex is complete SigningPayload, and call_data will never reach the end;
  /// 尾部布局与节点端 build_signing_payload / CitizenApp polkadart 编码一致: / The tail layout is consistent with the node-end build_signing_payload / CitizenApp polkadart coding:
  /// era(0x00 immortal,P-SIGN-001) + `Compact<nonce>` + `Compact<tip=0>`
  /// + mode(0x00) + 固定 73 字节(末字节 Option::None=0x00,immortal 下 / + mode(0x00) + fixed 73 bytes (last byte Option::None=0x00,immortal under
  /// birth hash 必等于 genesis hash)。 / Birth hash must be equal to genesis hash).
  /// 所有链上 extrinsic 分支统一以此判定 call_data 边界:既接受真实 payload, / All extrinsic branches on the chain are unified to determine the call_data boundary: both accept the real payload,
  /// 又防止在 call_data 后夹带任意字节骗签。 / And prevent any bytes from being scammed after call_data.
  static bool _hasValidSigningTail(Uint8List bytes, int callEnd) {
    if (callEnd < 2 || callEnd >= bytes.length) {
      return false;
    }
    var offset = callEnd;
    // CheckEra: immortal 单字节 0x00。 / CheckEra: immortal single byte 0x00.
    if (bytes[offset] != 0x00) {
      return false;
    }
    offset += 1;
    // CheckNonce签名扩展：以Compact<u32>编码交易序号。 / CheckNonce: Compact<u32>
    final (nonceValue, nonceSize) = _decodeCompactBigInt(bytes, offset);
    if (nonceValue == null ||
        nonceSize == 0 ||
        nonceValue > BigInt.from(0xffffffff) ||
        nonceSize !=
            (nonceValue < BigInt.from(64)
                ? 1
                : nonceValue < BigInt.from(16384)
                ? 2
                : nonceValue < (BigInt.one << 30)
                ? 4
                : 5)) {
      return false;
    }
    offset += nonceSize;
    // ChargeTransactionPayment签名扩展：以Compact<u128>编码小费。 / ChargeTransactionPayment: Compact<u128> tip
    final (tipValue, tipSize) = _decodeCompactBigInt(bytes, offset);
    // tip 不属于五类交易费；冷钱包必须在签名前拒绝任何非零 tip。 / Tip does not belong to the five types of transaction fees; cold wallets must reject any non-zero tip before signing.
    if (tipValue == null || tipSize != 1 || tipValue != BigInt.zero) {
      return false;
    }
    offset += tipSize;
    // CheckMetadataHash签名扩展：模式为Disabled，即0x00。 / CheckMetadataHash: mode=Disabled(0x00)
    if (offset >= bytes.length || bytes[offset] != 0x00) {
      return false;
    }
    offset += 1;
    if (bytes.length - offset != _signingTailFixedLen) {
      return false;
    }
    return readSigningPayloadContext(bytes) != null;
  }

  /// OnChina 部分 QR 直接携带裸 call_data；完整 SigningPayload 仍走严格尾部校验。 / OnChina part of QR directly carries naked call_data; the complete SigningPayload still goes through strict tail verification.
  static bool _hasCallDataEnd(Uint8List bytes, int callEnd) {
    return callEnd == bytes.length || _hasValidSigningTail(bytes, callEnd);
  }

  static bool _isValidDateInt(int value) {
    final year = value ~/ 10000;
    final month = (value ~/ 100) % 100;
    final day = value % 100;
    return year >= 1900 &&
        year <= 9999 &&
        month >= 1 &&
        month <= 12 &&
        day >= 1 &&
        day <= 31;
  }

  static String _formatDateInt(int value) {
    final year = value ~/ 10000;
    final month = (value ~/ 100) % 100;
    final day = value % 100;
    return '${year.toString().padLeft(4, '0')}-${month.toString().padLeft(2, '0')}-${day.toString().padLeft(2, '0')}';
  }

  /// 0x 小写 hex。 / 0x in small case hex.
  static String _bytesToLowerHex(Uint8List bytes) {
    return '0x${bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join()}';
  }

  /// Unix 秒 → 本机时区 `YYYY-MM-DD HH:mm`。 / Unix seconds → Local time zone `YYYY-MM-DD HH:mm`.
  static String _formatUnixSeconds(int seconds) {
    final local = DateTime.fromMillisecondsSinceEpoch(
      seconds * 1000,
      isUtc: true,
    ).toLocal();
    return '${local.year.toString().padLeft(4, '0')}-'
        '${local.month.toString().padLeft(2, '0')}-'
        '${local.day.toString().padLeft(2, '0')} '
        '${local.hour.toString().padLeft(2, '0')}:'
        '${local.minute.toString().padLeft(2, '0')}';
  }

  /// 严格解码产品正式发布授权。 / Strictly decode the official release authorization of products.
  ///
  /// SCALE 布局固定为：product_id、platform、version_tag 三个字符串，20 字节 / SCALE layout is fixed as: product_id, platform, version_tag three strings, 20 bytes
  /// source_sha，32 字节 artifact_sha256；独立公民服务端动作码17再跟随32字节最终Wrangler配置SHA-256； / source_sha, 32-byte artifact_sha256; independent CitizenServe action code 17 and then follow 32-bytes to finally configure Wrangler SHA-256;
  /// 然后是previous_deployment_id字符串， / Then there is the previous_deployment_id string,
  /// expires_at:u64 LE，nonce:[u8;32]。必须消费全部字节，防止尾部夹带字段。 / expires_at:u64 LE, nonce:[u8;32]. All bytes must be consumed to prevent the tail from being entamped.
  static DecodedPayload? _decodePublishAuthorization(
    Uint8List bytes, {
    bool citizenserveCloudflare = false,
  }) {
    var offset = 0;
    final product = _readStrictBoundedUtf8(bytes, offset, maxLength: 32);
    if (product == null || product.$1.isEmpty) {
      return null;
    }
    offset = product.$2;
    final platform = _readStrictBoundedUtf8(bytes, offset, maxLength: 32);
    if (platform == null || platform.$1.isEmpty) {
      return null;
    }
    offset = platform.$2;
    final version = _readStrictBoundedUtf8(bytes, offset, maxLength: 64);
    if (version == null ||
        !RegExp(r'^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$').hasMatch(version.$1)) {
      return null;
    }
    offset = version.$2;

    // 钱包自身不提供独立发布冷签，只接受这里明确登记的其他产品端。 / The wallet itself does not provide independent release of cold signatures, and only accepts other products clearly registered here.
    const productPlatforms = <String, Set<String>>{
      'citizenapp': {'ios', 'android'},
      // 产品端与部署供应商必须分离：公民网的端是 web，Cloudflare Pages / The product end must be separated from the deployment supplier: the end of the citizen network is web, Cloudflare Pages
      // 只是部署实现；公民服务端的正式端才是 cloudflare。 / It's just a deployment implementation; the official end of CitizenServe is cloudflare.
      'citizenweb': {'web'},
      'tuyulove': {'ios', 'android'},
      'tuyuserve': {'cloudflare'},
      'tuyuweb': {'web'},
      'tuyubooking': {'macos', 'linux', 'windows'},
    };
    if (citizenserveCloudflare
        ? product.$1 != 'citizenserve' || platform.$1 != 'cloudflare'
        : !(productPlatforms[product.$1]?.contains(platform.$1) ?? false)) {
      return null;
    }

    // 中文注释：冷钱包审阅必须显示产品唯一中文名；这里只做闭集映射， / Chinese comment: Cold wallet review must show the unique Chinese name of the product; only closed set mapping is done here,
    // 不接受调用端提供展示文案，避免签名内容与用户看到的产品身份分离。 / Do not accept the display copy provided by the caller to avoid separating the signature content from the product identity seen by the user.
    const productNamesZh = <String, String>{
      'citizenapp': '公民',
      'citizenserve': '公民服务端',
      'citizenweb': '公民官网',
      'tuyulove': '途遇',
      'tuyuserve': '途遇服务端',
      'tuyuweb': '途遇官网',
      'tuyubooking': '途遇商家端',
    };
    const platformNames = <String, String>{
      'ios': 'iOS',
      'android': 'Android',
      'cloudflare': 'Cloudflare',
      'web': 'Web',
      'macos': 'macOS',
      'linux': 'Linux',
      'windows': 'Windows',
    };
    final hasCloudflareConfiguration = citizenserveCloudflare;
    if (offset + 20 + 32 + (hasCloudflareConfiguration ? 32 : 0) >
        bytes.length) {
      return null;
    }
    final sourceSha = _bytesToLowerHex(bytes.sublist(offset, offset + 20));
    offset += 20;
    final artifactSha = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    offset += 32;
    String? configSha;
    if (hasCloudflareConfiguration) {
      final configuration = bytes.sublist(offset, offset + 32);
      if (configuration.every((byte) => byte == 0)) {
        return null;
      }
      configSha = _bytesToLowerHex(configuration);
      offset += 32;
    }
    final previous = _readStrictBoundedUtf8(bytes, offset, maxLength: 128);
    if (previous == null || previous.$1.isEmpty) {
      return null;
    }
    offset = previous.$2;
    if (offset + 8 + 32 != bytes.length) {
      return null;
    }
    final expiresAt = _readU64Le(bytes, offset);
    offset += 8;
    final nonce = bytes.sublist(offset, offset + 32);
    if (expiresAt <= 0 || nonce.every((byte) => byte == 0)) {
      return null;
    }

    final fields = <String, String>{
      'product_id': product.$1,
      'platform': platform.$1,
      'version_tag': version.$1,
      'source_sha': sourceSha,
      'artifact_sha256': artifactSha,
      'config_sha256': ?configSha,
      'previous_deployment_id': previous.$1,
      'expires_at': expiresAt.toString(),
      'nonce': _bytesToLowerHex(nonce),
    };
    return DecodedPayload(
      action: citizenserveCloudflare
          ? 'citizenserve_cloudflare_publish'
          : 'publish',
      summary: _text("授权发布 {arg0} {arg1} 到 {arg2}", [
        (productNamesZh[product.$1]).toString(),
        (version.$1).toString(),
        (platformNames[platform.$1]).toString(),
      ]),
      fields: fields,
      reviewFields: fields,
    );
  }

  /// 节点部署格式2与共享协议逐字节一致；只审阅包的平台、版本、哈希及本次身份授权。 / The node deployment format 2 is consistent with the shared protocol by byte; only review the platform, version, hash and identity authorization of the package.
  static DecodedPayload? _decodeNodeDeployAuthorization(Uint8List bytes) {
    const product = 'citizenchain';
    final productBytes = utf8.encode(product);
    if (bytes.length < 1 + productBytes.length + 1 || bytes[0] != 2) {
      return null;
    }
    for (var index = 0; index < productBytes.length; index++) {
      if (bytes[index + 1] != productBytes[index]) {
        return null;
      }
    }
    var offset = 1 + productBytes.length;
    final kind = bytes[offset++];
    if (kind != 1 && kind != 2) {
      return null;
    }

    String? readText(int maximum) {
      if (offset >= bytes.length) {
        return null;
      }
      final length = bytes[offset++];
      if (length < 1 || length > maximum || offset + length > bytes.length) {
        return null;
      }
      final part = bytes.sublist(offset, offset + length);
      offset += length;
      try {
        return utf8.decode(part, allowMalformed: false);
      } on FormatException {
        return null;
      }
    }

    final nodeId = readText(64);
    final ip = readText(45);
    final platform = readText(32);
    final version = readText(255);
    if (nodeId == null ||
        ip == null ||
        platform == null ||
        version == null ||
        !RegExp(r'^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$').hasMatch(nodeId) ||
        !RegExp(r'^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$').hasMatch(platform) ||
        version.runes.any(
          (value) => value < 32 || (value >= 127 && value <= 159),
        ) ||
        InternetAddress.tryParse(ip)?.address != ip ||
        offset + 32 + 9 + 8 + 32 != bytes.length) {
      return null;
    }
    final artifactBytes = bytes.sublist(offset, offset + 32);
    final artifact = _bytesToLowerHex(artifactBytes);
    offset += 32;
    final taskBytes = bytes.sublist(offset, offset + 9);
    final taskId = String.fromCharCodes(taskBytes);
    offset += 9;
    final expiresAt = _readU64Le(bytes, offset);
    offset += 8;
    final nonceBytes = bytes.sublist(offset, offset + 32);
    final nonce = _bytesToLowerHex(nonceBytes);
    if (nonceBytes.every((value) => value == 0) ||
        !RegExp(r'^[1-9][0-9]{8}$').hasMatch(taskId) ||
        expiresAt <= 0) {
      return null;
    }
    final kindName = kind == 1 ? '权威节点' : '权益节点';
    final fields = <String, String>{
      'product_id': product,
      'deployment_kind': kindName,
      'node_id': nodeId,
      'server_ip': ip,
      'platform': platform,
      'version': version,
      'artifact_sha256': artifact,
      'task_id': taskId,
      'expires_at': expiresAt.toString(),
      'nonce': nonce,
    };
    return DecodedPayload(
      action: 'node_deploy',
      summary: _text("授权部署 {arg0} {arg1} 到 {arg2}", [
        (kindName).toString(),
        (nodeId).toString(),
        (ip).toString(),
      ]),
      fields: fields,
      reviewFields: {...fields, 'product_id': '公民链'},
    );
  }

  /// 32 字节账户/公钥 bytes → CitizenChain CC58 地址。 / 32 byte account/ public key bytes → CitizenChain CC58 address.
  static String _bytesToCc58(Uint8List bytes) {
    return _address(bytes.toList());
  }

  static bool _isCanonicalHex32(String value) {
    return RegExp(r'^0x[0-9a-f]{64}$').hasMatch(value);
  }

  static Uint8List _hexToBytes(String input) {
    if (!input.startsWith('0x')) {
      return Uint8List(0);
    }
    final text = input.substring(2);
    if (text.isEmpty ||
        text.length.isOdd ||
        !RegExp(r'^[0-9a-f]+$').hasMatch(text)) {
      return Uint8List(0);
    }
    return Uint8List.fromList(
      List<int>.generate(
        text.length ~/ 2,
        (i) => int.parse(text.substring(i * 2, i * 2 + 2), radix: 16),
        growable: false,
      ),
    );
  }

  /// 读取 little-endian u64。 / Read little-endian u64.
  ///
  /// 注意：Dart int 在 native 平台为 64 位，在 Web 平台为 53 位。 / Note: Dart int is 64 bits on the native platform and 53 bits on the Web platform.
  /// 此方法仅适用于 Flutter mobile（native），Web 环境下大 u64 值会溢出。 / This method is only applicable to Flutter mobile (native), and large u64 values will overflow in the Web environment.
  static int _readU64Le(Uint8List bytes, int offset) {
    var value = 0;
    for (var i = 7; i >= 0; i--) {
      value = (value << 8) | bytes[offset + i];
    }
    return value;
  }

  static int _readU32Le(Uint8List bytes, int offset) {
    return bytes[offset] |
        (bytes[offset + 1] << 8) |
        (bytes[offset + 2] << 16) |
        (bytes[offset + 3] << 24);
  }

  static BigInt _readU128Le(Uint8List bytes, int offset) {
    var value = BigInt.zero;
    for (var i = 15; i >= 0; i--) {
      value = (value << 8) | BigInt.from(bytes[offset + i]);
    }
    return value;
  }

  static int _minimumRegularThreshold(int adminsLen) => 1;

  /// 个人多签管理员集合变更阈值合法性。 / Individual multi-sign administrators set to change the threshold legality.
  static bool _validAdminChangeThreshold(
    String code,
    int adminsLen,
    int threshold,
  ) {
    return InstitutionCode.isPersonal(code) &&
        adminsLen >= 2 &&
        threshold > 0 &&
        threshold <= adminsLen;
  }

  static bool _validAdminChangePalletForCode(
    int palletIndex,
    int callIndex,
    String code,
  ) {
    if (palletIndex == PalletRegistry.personalPallet) {
      return callIndex == PalletRegistry.proposePersonalAdminSetChangeCall &&
          InstitutionCode.isPersonal(code);
    }
    return false;
  }

  static String _adminSetChangeActionForPallet(int palletIndex) {
    return switch (palletIndex) {
      PalletRegistry.personalPallet => 'propose_personal_admin_set_change',
      _ => 'propose_unknown_admin_set_change',
    };
  }

  /// 解码 SCALE `Compact<BigInt>`，返回 (值, 消耗字节数)。 / Decode SCALE `Compact<BigInt>` and return (value, number of bytes consumed).
  static (BigInt?, int) _decodeCompactBigInt(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return (null, 0);
    }
    final mode = bytes[offset] & 0x03;
    switch (mode) {
      case 0:
        return (BigInt.from(bytes[offset] >> 2), 1);
      case 1:
        if (offset + 2 > bytes.length) {
          return (null, 0);
        }
        final val = ((bytes[offset + 1] << 8) | bytes[offset]) >> 2;
        return (BigInt.from(val), 2);
      case 2:
        if (offset + 4 > bytes.length) {
          return (null, 0);
        }
        final val =
            ((bytes[offset + 3] << 24) |
                (bytes[offset + 2] << 16) |
                (bytes[offset + 1] << 8) |
                bytes[offset]) >>
            2;
        return (BigInt.from(val), 4);
      case 3:
        final byteLen = (bytes[offset] >> 2) + 4;
        if (offset + 1 + byteLen > bytes.length) {
          return (null, 0);
        }
        var value = BigInt.zero;
        for (var i = byteLen - 1; i >= 0; i--) {
          value = (value << 8) | BigInt.from(bytes[offset + 1 + i]);
        }
        return (value, 1 + byteLen);
      default:
        return (null, 0);
    }
  }

  /// 解码 SCALE `Compact<u32>`，返回 (值, 消耗字节数)。 / Decode SCALE `Compact<u32>` and return (value, number of bytes consumed).
  static (int, int) _decodeCompactU32(Uint8List bytes, int offset) {
    final (value, size) = _decodeCompactBigInt(bytes, offset);
    return (value?.toInt() ?? 0, size);
  }

  /// 解码 SCALE `Vec<u8>` 并按 UTF-8 转字符串。 / Decode SCALE `Vec<u8>` and convert the string according to UTF-8.
  static (String?, int) _readUtf8Vec(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return (null, offset);
    }
    final (len, lenSize) = _decodeCompactU32(bytes, offset);
    if (lenSize == 0) {
      return (null, offset);
    }
    offset += lenSize;
    if (offset + len > bytes.length) {
      return (null, offset);
    }
    final text = utf8.decode(
      bytes.sublist(offset, offset + len),
      allowMalformed: true,
    );
    return (text, offset + len);
  }

  /// 严格读取链上 `RoleCode`：非空、最多 64 字节且必须是合法 UTF-8。 / Strictly read `RoleCode` on the chain: non-empty, up to 64 bytes and must be legal UTF-8.
  static (String, int)? _readRoleCode(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return null;
    }
    final (len, lenSize) = _decodeCompactU32(bytes, offset);
    if (lenSize == 0 || len == 0 || len > 64) {
      return null;
    }
    final start = offset + lenSize;
    final end = start + len;
    if (end > bytes.length) {
      return null;
    }
    try {
      return (utf8.decode(bytes.sublist(start, end)), end);
    } on FormatException {
      return null;
    }
  }

  static (String?, int)? _readOptionalRoleCode(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return null;
    }
    final variant = bytes[offset++];
    if (variant == 0) {
      return (null, offset);
    }
    if (variant != 1) {
      return null;
    }
    final role = _readRoleCode(bytes, offset);
    if (role == null) {
      return null;
    }
    return (role.$1, role.$2);
  }

  /// 严格解码统一的 `Vec<Admin>`。 / Strictly decode the unified `Vec<Admin>`.
  ///
  /// 个人成员的SCALE顺序为account_id、family_name、given_name；姓名仅作备注。 / The SCALE order of individual members is account_id, family_name, given_name; the name is only a note.
  /// 个人成员按账户去重，不含人员CID字段。 / Individual members are de-weighted by account, excluding personnel CID fields.
  static (List<_DecodedAdminPerson>, int)? _readAdminPersons(
    Uint8List bytes,
    int offset, {
    required int minCount,
    required int maxCount,
  }) {
    final (count, countSize) = _decodeCompactU32(bytes, offset);
    if (countSize == 0 || count < minCount || count > maxCount) {
      return null;
    }
    offset += countSize;
    final seen = <String>{};
    final admins = <_DecodedAdminPerson>[];
    for (var index = 0; index < count; index++) {
      if (offset + 32 > bytes.length) {
        return null;
      }
      final accountBytes = Uint8List.fromList(
        bytes.sublist(offset, offset + 32),
      );
      offset += 32;
      final accountHex = _bytesToLowerHex(accountBytes);
      if (!seen.add(accountHex)) {
        return null;
      }
      final familyNameRead = _readAdminName(bytes, offset, allowEmpty: true);
      if (familyNameRead == null) {
        return null;
      }
      offset = familyNameRead.$2;
      final givenNameRead = _readAdminName(bytes, offset, allowEmpty: true);
      if (givenNameRead == null) {
        return null;
      }
      offset = givenNameRead.$2;
      admins.add((
        accountBytes: accountBytes,
        accountId: accountHex,
        familyName: familyNameRead.$1,
        givenName: givenNameRead.$1,
      ));
    }
    return (List<_DecodedAdminPerson>.unmodifiable(admins), offset);
  }

  /// 管理员姓、名各自最多 128 字节；公权资料当前允许为空。 / The administrator's surname and first name can be up to 128 bytes each; the public information is currently allowed to be empty.
  static (String, int)? _readAdminName(
    Uint8List bytes,
    int offset, {
    bool allowEmpty = false,
  }) {
    if (offset >= bytes.length) {
      return null;
    }
    final (length, lengthSize) = _decodeCompactU32(bytes, offset);
    if (lengthSize == 0 || (!allowEmpty && length < 1) || length > 128) {
      return null;
    }
    final start = offset + lengthSize;
    final end = start + length;
    if (end > bytes.length) {
      return null;
    }
    try {
      return (utf8.decode(bytes.sublist(start, end)), end);
    } on FormatException {
      return null;
    }
  }

  static String _adminMachineValue(List<_DecodedAdminPerson> admins) {
    return jsonEncode([
      for (final admin in admins)
        {
          'account_id': admin.accountId,
          'family_name': admin.familyName,
          'given_name': admin.givenName,
        },
    ]);
  }

  static String _adminReviewValue(List<_DecodedAdminPerson> admins) {
    return admins
        .map((admin) {
          final name = '${admin.familyName}${admin.givenName}';
          final profile = name;
          return '${profile.isEmpty ? _text("资料待完善") : profile}(${_bytesToCc58(admin.accountBytes)})';
        })
        .join('、');
  }

  /// 两个真实结构共用向量布局；只有治理结构在末尾包含法代Option。 / The two real structures share the vector layout; only the governance structure contains the legal generation Option at the end.
  static (String, int, int)? _readRoleGovernance(
    Uint8List bytes,
    int offset, {
    bool registration = false,
    required bool isPublic,
  }) {
    final details = <String>[];
    final mutations = _readRoleMutations(
      bytes,
      offset,
      registration: registration,
      isPublic: isPublic,
      details: details,
    );
    if (mutations == null) {
      return null;
    }
    final changes = _readAssignmentChanges(
      bytes,
      mutations.$2,
      registration: registration,
      isPublic: isPublic,
      details: details,
    );
    if (changes == null) {
      return null;
    }
    offset = changes.$2;
    var legal = '';
    if (!registration) {
      final read = _readLegalRepresentativeChange(
        bytes,
        offset,
        isPublic: isPublic,
      );
      if (read == null) {
        return null;
      }
      legal = read.$1;
      offset = read.$2;
    }
    if (mutations.$1 == 0 && changes.$1 == 0 && legal.isEmpty) {
      return null;
    }
    return (
      '${mutations.$1} 个岗位生命周期操作，${changes.$1} 个任职集合变更${legal.isEmpty ? '' : '；$legal'}${details.isEmpty ? '' : '；${details.join('；')}'}',
      offset,
      mutations.$1,
    );
  }

  /// Create按Runtime顺序读取名称、任期要求、seats、权限和人员CID任职。 / Create reads the name, term requirements, seats, permissions and personnel CID positions in Runtime order.
  static (int, int)? _readRoleMutations(
    Uint8List bytes,
    int offset, {
    bool registration = false,
    required bool isPublic,
    required List<String> details,
  }) {
    final (count, countSize) = _decodeCompactU32(bytes, offset);
    if (countSize == 0 || count > 1989) {
      return null;
    }
    offset += countSize;
    final seen = <String>{};
    for (var index = 0; index < count; index++) {
      if (offset >= bytes.length) {
        return null;
      }
      final variant = bytes[offset++];
      if (registration && variant != 0) {
        return null;
      }
      if (variant == 0) {
        final name = _readStrictBoundedUtf8(bytes, offset, maxLength: 128);
        if (name == null || name.$1.isEmpty) {
          return null;
        }
        offset = name.$2;
        if (offset + 5 > bytes.length || bytes[offset] > 1) {
          return null;
        }
        final termRequired = bytes[offset++] == 1;
        final seats = _readU32Le(bytes, offset);
        offset += 4;
        if (seats == 0 || seats > 1989) {
          return null;
        }
        details.add('创建岗位：${name.$1}，席位$seats，${termRequired ? '有任期' : '无任期'}');
        final permissions = _skipRolePermissionSpecs(
          bytes,
          offset,
          details: details,
        );
        if (permissions == null || permissions.$1 == 0) {
          return null;
        }
        final assignments = _readAssignmentTargets(
          bytes,
          permissions.$2,
          registration: registration,
          retainedAllowed: false,
          isPublic: isPublic,
          details: details,
          termRequired: termRequired,
        );
        if (assignments == null || assignments.$1 > seats) {
          return null;
        }
        offset = assignments.$2;
      } else if (variant == 3) {
        final code = _readRoleCode(bytes, offset);
        if (code == null || !code.$1.startsWith('R_') || !seen.add(code.$1)) {
          return null;
        }
        offset = code.$2;
        if (offset + 6 > bytes.length || bytes[offset] > 1) {
          return null;
        }
        final term = bytes[offset++] == 1;
        final seats = _readU32Le(bytes, offset);
        offset += 4;
        final status = bytes[offset++];
        if (seats == 0 || seats > 1989 || status > 1) {
          return null;
        }
        details.add(
          '配置岗位${code.$1}：席位$seats，${term ? '有任期' : '无任期'}，${status == 0 ? '启用' : '停用'}',
        );
      } else if (variant == 1 || variant == 2) {
        final code = _readRoleCode(bytes, offset);
        if (code == null || !seen.add(code.$1)) {
          return null;
        }
        offset = code.$2;
        if (variant == 1) {
          final name = _readStrictBoundedUtf8(bytes, offset, maxLength: 128);
          if (name == null || name.$1.isEmpty) {
            return null;
          }
          offset = name.$2;
          details.add('岗位${code.$1}改名为${name.$1}');
        } else {
          details.add('删除岗位${code.$1}');
        }
      } else {
        return null;
      }
    }
    return (count, offset);
  }

  static (int, int)? _skipRolePermissionSpecs(
    Uint8List bytes,
    int offset, {
    List<String>? details,
  }) {
    final (count, countSize) = _decodeCompactU32(bytes, offset);
    if (countSize == 0 || count > 256) {
      return null;
    }
    offset += countSize;
    final seen = <String>{};
    for (var index = 0; index < count; index++) {
      final moduleTag = _readUtf8Vec(bytes, offset);
      if (moduleTag.$1 == null ||
          moduleTag.$1!.isEmpty ||
          utf8.encode(moduleTag.$1!).length > 32) {
        return null;
      }
      offset = moduleTag.$2;
      if (offset + 5 > bytes.length) {
        return null;
      }
      final actionCode = _readU32Le(bytes, offset);
      offset += 4;
      final operation = bytes[offset++];
      if (operation > 1 ||
          !seen.add('${moduleTag.$1}:$actionCode:$operation')) {
        return null;
      }
      details?.add(
        '权限：${moduleTag.$1} / 业务$actionCode / ${operation == 0 ? '发起' : '投票'}',
      );
    }
    return (count, offset);
  }

  /// 同一岗位内以person_cid去重；签名钱包不属于任职载荷。 / In the same position, use person_cid to remove weight; the signature wallet does not belong to the service load.
  static (int, int)? _readAssignmentTargets(
    Uint8List bytes,
    int offset, {
    bool registration = false,
    bool retainedAllowed = true,
    required bool isPublic,
    required List<String> details,
    bool? termRequired,
  }) {
    final (count, countSize) = _decodeCompactU32(bytes, offset);
    if (countSize == 0 || count > 1989) {
      return null;
    }
    offset += countSize;
    final seen = <String>{};
    for (var index = 0; index < count; index++) {
      final person = _readPersonCid(bytes, offset, isPublic: isPublic);
      if (person == null || !seen.add(person.$1)) {
        return null;
      }
      offset = person.$2;
      if (offset + 9 > bytes.length) {
        return null;
      }
      final start = _readU32Le(bytes, offset);
      final end = _readU32Le(bytes, offset + 4);
      offset += 8;
      if ((termRequired == true && (start == 0 || end < start)) ||
          (termRequired == false && (start != 0 || end != 0)) ||
          (termRequired == null &&
              !((start == 0 && end == 0) || (start > 0 && end >= start)))) {
        return null;
      }
      final source = bytes[offset++];
      if (registration ? source > 5 : source != 5) {
        return null;
      }
      final (refLength, refSize) = _decodeCompactU32(bytes, offset);
      if (refSize == 0 || refLength > 128) {
        return null;
      }
      offset += refSize;
      if (offset + refLength >= bytes.length) {
        return null;
      }
      final reference = bytes.sublist(offset, offset + refLength);
      offset += refLength;
      // 登记仅允许新Registry空引用或保留已有来源；链状态真实性仍由Runtime核验。 / Registration is only allowed to empty references or retain existing sources; the authenticity of the chain status is still verified by Runtime.
      if (registration &&
          ((!retainedAllowed && (source != 1 || refLength != 0)) ||
              (retainedAllowed && refLength == 0 && source != 1))) {
        return null;
      }
      final status = bytes[offset++];
      if (status != 0) {
        return null;
      }
      const sources = ['创世', '注册局', '普选', '互选', '提名任免', '机构内部治理'];
      final origin = refLength == 0
          ? '本次${sources[source]}生成引用'
          : '${sources[source]}来源 ${_bytesToLowerHex(reference)}';
      details.add('任职人员：${person.$1}，任期$start—$end，$origin');
    }
    return (count, offset);
  }

  static (int, int)? _readAssignmentChanges(
    Uint8List bytes,
    int offset, {
    bool registration = false,
    required bool isPublic,
    required List<String> details,
  }) {
    final (count, countSize) = _decodeCompactU32(bytes, offset);
    if (countSize == 0 || count > 1989) {
      return null;
    }
    offset += countSize;
    final seen = <String>{};
    for (var index = 0; index < count; index++) {
      final role = _readRoleCode(bytes, offset);
      if (role == null || !seen.add(role.$1)) {
        return null;
      }
      final roleDetails = <String>[];
      final assignments = _readAssignmentTargets(
        bytes,
        role.$2,
        registration: registration,
        isPublic: isPublic,
        details: roleDetails,
      );
      if (assignments == null) {
        return null;
      }
      offset = assignments.$2;
      details.add(
        '岗位${role.$1}的完整任职集合（${assignments.$1}人）：${roleDetails.join('；')}',
      );
    }
    return (count, offset);
  }

  static (String, int)? _readLegalRepresentativeChange(
    Uint8List bytes,
    int offset, {
    required bool isPublic,
  }) {
    if (offset >= bytes.length) {
      return null;
    }
    final option = bytes[offset++];
    if (option == 0) {
      return ('', offset);
    }
    if (option != 1 || offset >= bytes.length) {
      return null;
    }
    final variant = bytes[offset++];
    if (variant == 1) {
      return ('解除法定代表人', offset);
    }
    if (variant != 0) {
      return null;
    }
    final family = _readAdminName(bytes, offset);
    if (family == null) {
      return null;
    }
    final given = _readAdminName(bytes, family.$2);
    if (given == null) {
      return null;
    }
    final person = _readPersonCid(bytes, given.$2, isPublic: isPublic);
    if (person == null) {
      return null;
    }
    return ('法定代表人：${family.$1}${given.$1}，${person.$1}', person.$2);
  }

  /// 离线端校验人员CID的公开类型与布局；完整CID绑定及授权仍由Runtime裁决。 / The public type and layout of the CID of the offline verification personnel; the complete CID binding and authorization are still ruled by Runtime.
  static (String, int)? _readPersonCid(
    Uint8List bytes,
    int offset, {
    required bool isPublic,
  }) {
    final cid = _readCidNumber(bytes, offset);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1)) {
      return null;
    }
    final code = cid.$1.split('-')[1].substring(0, 4);
    if (code != 'CTZN' && (isPublic || code != 'NATP')) {
      return null;
    }
    return cid;
  }

  /// OnchainIssue 元数据字段的严格 `BoundedVec<u8>` 解码。 / Strict `BoundedVec<u8>` decoding of the OnchainIssue metadata field.
  /// 非法 UTF-8、越界长度或截断一律拒绝，禁止展示替换字符后继续签名。 / Illegal UTF-8, cross-border length or truncation are all rejected, and it is forbidden to continue signing after displaying replacement characters.
  static (String, int)? _readStrictBoundedUtf8(
    Uint8List bytes,
    int offset, {
    required int maxLength,
  }) {
    final (length, compactSize) = _decodeCompactU32(bytes, offset);
    if (compactSize == 0 || length > maxLength) {
      return null;
    }
    final start = offset + compactSize;
    final end = start + length;
    if (end > bytes.length) {
      return null;
    }
    try {
      return (utf8.decode(bytes.sublist(start, end)), end);
    } on FormatException {
      return null;
    }
  }

  /// 严格读取 `CidOccupyAuthorization` 模板: / Strictly read the `CidOccupyAuthorization` template:
  /// genesis_hash + cid_number + account_id(零槽) + revision=0 + expires_at。 / genesis_hash + cid_number + account_id (zero slot) + revision=0 + expires_at.
  static DecodedCidAccountAuthorizationTemplate?
  readCidOccupyAuthorizationTemplate(Uint8List bytes) {
    if (bytes.length < 33 || (bytes[32] & 0x03) != 0) {
      return null;
    }
    var offset = 32;
    final cidRead = _readCidNumber(bytes, offset);
    if (cidRead == null) {
      return null;
    }
    offset = cidRead.$2;
    final accountOffset = offset;
    if (!_hasZeroAccountSlot(bytes, accountOffset)) {
      return null;
    }
    offset += 32;
    if (offset + 16 != bytes.length) {
      return null;
    }
    final expectedBindingRevision = _readU64Le(bytes, offset);
    offset += 8;
    final expiresAt = _readU64Le(bytes, offset);
    if (expectedBindingRevision != 0 || expiresAt <= 0) {
      return null;
    }
    return DecodedCidAccountAuthorizationTemplate._(
      payload: bytes,
      genesisHash: _bytesToLowerHex(bytes.sublist(0, 32)),
      cidNumber: cidRead.$1,
      currentAccountId: null,
      expectedBindingRevision: expectedBindingRevision,
      expiresAt: expiresAt,
      accountOffset: accountOffset,
    );
  }

  /// 严格读取 `CidRebindAuthorization` 模板: / Strictly read the `CidRebindAuthorization` template:
  /// genesis_hash + cid_number + current_account_id + new_account_id(零槽) + revision + expires_at。 / genesis_hash + cid_number + current_account_id + new_account_id (zero slot) + revision + expires_at.
  static DecodedCidAccountAuthorizationTemplate?
  readCidRebindAuthorizationTemplate(Uint8List bytes) {
    if (bytes.length < 65 || (bytes[32] & 0x03) != 0) {
      return null;
    }
    var offset = 32;
    final cidRead = _readCidNumber(bytes, offset);
    if (cidRead == null) {
      return null;
    }
    offset = cidRead.$2;
    if (offset + 32 > bytes.length) {
      return null;
    }
    final currentAccountId = bytes.sublist(offset, offset + 32);
    offset += 32;
    final accountOffset = offset;
    if (!_hasZeroAccountSlot(bytes, accountOffset)) {
      return null;
    }
    offset += 32;
    if (offset + 16 != bytes.length) {
      return null;
    }
    final expectedBindingRevision = _readU64Le(bytes, offset);
    offset += 8;
    final expiresAt = _readU64Le(bytes, offset);
    if (expectedBindingRevision <= 0 || expiresAt <= 0) {
      return null;
    }
    return DecodedCidAccountAuthorizationTemplate._(
      payload: bytes,
      genesisHash: _bytesToLowerHex(bytes.sublist(0, 32)),
      cidNumber: cidRead.$1,
      currentAccountId: _bytesToLowerHex(currentAccountId),
      expectedBindingRevision: expectedBindingRevision,
      expiresAt: expiresAt,
      accountOffset: accountOffset,
    );
  }

  static bool _hasZeroAccountSlot(Uint8List bytes, int offset) {
    if (offset + 32 > bytes.length) {
      return false;
    }
    for (var index = offset; index < offset + 32; index++) {
      if (bytes[index] != 0) {
        return false;
      }
    }
    return true;
  }

  /// 解码机构/公民 CID。CID 是最多 32 字节的非空 ASCII，所有机构交易都显式携带， / Decoding agency/citizen CID. CID is a non-empty ASCII with a maximum of 32 bytes, and all institutional transactions are explicitly carried.
  /// 离线端不得从机构账户反推或回落出一个 CID。 / The offline side shall not push back or drop a CID from the institutional account.
  static (String, int)? _readCidNumber(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return null;
    }
    final (len, lenSize) = _decodeCompactU32(bytes, offset);
    if (lenSize == 0 || len == 0 || len > 32) {
      return null;
    }
    final start = offset + lenSize;
    final end = start + len;
    if (end > bytes.length) {
      return null;
    }
    final raw = bytes.sublist(start, end);
    if (raw.any((byte) => byte < 0x21 || byte > 0x7e)) {
      return null;
    }
    return (ascii.decode(raw), end);
  }

  /// 解码 `Option<CidNumber>`；只接受规范的 0/1 判别值。 / Decode `Option<CidNumber>`; only accept the standardized 0/1 discrimination value.
  static (String?, int)? _readOptionalCidNumber(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return null;
    }
    final tag = bytes[offset++];
    if (tag == 0) {
      return (null, offset);
    }
    if (tag != 1) {
      return null;
    }
    final cidRead = _readCidNumber(bytes, offset);
    if (cidRead == null) {
      return null;
    }
    return (cidRead.$1, cidRead.$2);
  }

  /// 岗位访问凭证的机构 kind 与机构码是否匹配。 / Whether the institution kind of the job access certificate matches the institution code.
  ///
  /// 固定二进制合同仅接受 0 公权机构、1 私权机构；个人多签不能授权机构岗位。 / Fixed binary contracts only accept 0 public authority institutions and 1 private authority agency; individuals who sign too much cannot authorize institutional positions.
  static bool _roleAccessKindMatchesCode(String code, int kind) {
    if (InstitutionCode.isPublicLegal(code) ||
        InstitutionCode.isFixedGovernance(code)) {
      return kind == 0;
    }
    if (InstitutionCode.isPrivateLegal(code)) {
      return kind == 1;
    }
    // 非法人机构由上层明确路由到公权或私权实体，两个机构 kind 都合法。 / Unincorporated institutions are clearly routed from the upper level to public or private entities, and both institutions are legal.
    if (InstitutionCode.isUnincorporated(code)) {
      return kind == 0 || kind == 1;
    }
    return false;
  }

  static bool _hasPrefix(Uint8List bytes, Uint8List prefix) {
    if (bytes.length < prefix.length) {
      return false;
    }
    for (var i = 0; i < prefix.length; i++) {
      if (bytes[i] != prefix[i]) {
        return false;
      }
    }
    return true;
  }

  /// 分 → 元字符串（带千分位）。 / Division → metastring (with thousandth places).
  static String _fenToYuan(BigInt fen) {
    final decimals = _network?.tokenDecimals;
    if (decimals == null) {
      return _text('{arg0}（最小单位）', [fen.toString()]);
    }
    final factor = BigInt.from(10).pow(decimals);
    final negative = fen.isNegative ? '-' : '';
    final value = fen.abs();
    final whole = (value ~/ factor).toString().replaceAllMapped(
      RegExp(r'(\d)(?=(\d{3})+(?!\d))'),
      (match) => '${match[1]},',
    );
    return decimals == 0
        ? '$negative$whole'
        : '$negative$whole.${(value % factor).toString().padLeft(decimals, '0')}';
  }

  /// 截断地址显示。 / The truncated address display.
  static String _truncateAddress(String addr) {
    if (addr.length <= 16) {
      return addr;
    }
    return '${addr.substring(0, 8)}...${addr.substring(addr.length - 6)}';
  }
}

class QrReviewService {
  const QrReviewService({required this.context});
  final ReviewContext context;
  OfflineSignVerification verifyPayload(
    SignReviewRequest request, {
    String? accountId,
  }) {
    final body = request;
    // 审阅页也核对所选账户，避免直到确认签名才发现错账户。 / Check the selected account during review, before confirmation.
    if (accountId != null && accountId != body.signerAccountId) {
      return OfflineSignVerification(
        decoded: null,
        status: SignDecisionStatus.reject,
        actionLabel: null,
        rejectReason: context.formatText("签名请求指定的账户与所选账户不一致，已拒绝签名"),
      );
    }
    final actionName = GeneratedQrActionRegistry.actionLabelForCode(
      body.action,
    );
    if (actionName == null) {
      return OfflineSignVerification(
        decoded: null,
        status: SignDecisionStatus.reject,
        actionLabel: null,
        rejectReason: context.formatText("未登记的签名动作，已拒绝签名"),
      );
    }

    final qrActionLabel = context.formatText(actionName);

    if (body.action == QrActions.login) {
      if (utf8.decode(body.payloadBytes, allowMalformed: false) != 'onchina') {
        return OfflineSignVerification(
          decoded: null,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("登录二维码载荷无效"),
        );
      }
      return OfflineSignVerification(
        status: SignDecisionStatus.normal,
        actionLabel: qrActionLabel,
        decoded: DecodedPayload(
          action: 'login',
          summary: context.formatText("登录链上中国平台"),
          fields: {
            'system': '链上中国平台',
            'account_id': body.signerAccountId,
            'expires_at': '${request.expiresAt}',
          },
        ),
      );
    }
    // Runtime 升级只在 QR 中携带 32B 待签摘要,原始 WASM call_data 留在生成端 session。 / The Runtime upgrade only carries the 32B to-sign summary in the QR, and the original WASM call_data is left in the generation session.
    if (QrActions.isRuntimeHashOnly(body.action)) {
      if (body.payloadBytes.length == 32) {
        return OfflineSignVerification(
          decoded: null,
          status: SignDecisionStatus.normal,
          actionLabel: qrActionLabel,
        );
      }
      return OfflineSignVerification(
        decoded: null,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("Runtime 升级签名载荷必须是 32 字节哈希，已拒绝签名"),
      );
    }

    if (QrActions.isSelfAccountDomainAction(body.action) &&
        !RegExp(r'^0x[0-9a-f]{64}$').hasMatch(body.signerAccountId)) {
      return OfflineSignVerification(
        decoded: null,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: '钱包绑定请求必须指定签名账户',
      );
    }

    // 目标链来自请求本身；绝不从账户地址显示设置推断。 / Resolve from request, never display preference.
    final payloadContext = QrActions.isChainAction(body.action)
        ? PayloadDecoder.readSigningPayloadContext(body.payloadBytes)
        : null;
    ReviewNetwork? network = context.networkByGenesis(
      payloadContext?.genesisHash,
    );
    var decoded = PayloadDecoder.decode(
      body.payloadHex,
      expectedAction: QrActions.actionKeyForCode(body.action),
      context: context.withNetwork(network),
    );
    final domainGenesis =
        decoded?.fields['genesis_hash'] ??
        decoded?.fields['chain_genesis_hash'];
    if (network == null && domainGenesis != null) {
      network = context.networkByGenesis(domainGenesis);
      if (network != null) {
        decoded = PayloadDecoder.decode(
          body.payloadHex,
          expectedAction: QrActions.actionKeyForCode(body.action),
          context: context.withNetwork(network),
        );
      }
    }

    if (body.action == QrActions.topup &&
        decoded != null &&
        decoded.fields['account_id'] != body.signerAccountId) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("充值目标账户与签名账户不一致，已拒绝签名"),
      );
    }
    if (decoded != null &&
        decoded.fields.containsKey('recipient_account_ids')) {
      final accounts =
          jsonDecode(decoded.fields['recipient_account_ids']!) as List;
      if (accounts.contains(body.signerAccountId)) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("收款账户不能与付款账户相同，已拒绝签名"),
        );
      }
    }
    if (decoded == null) {
      return OfflineSignVerification(
        decoded: null,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason:
            body.payloadBytes.length == 32 &&
                QrActions.isChainAction(body.action)
            ? context.formatText("普通链交易不能只签 32 字节哈希，已拒绝签名")
            : context.formatText("签名载荷无法解码，已拒绝签名"),
      );
    }

    // 同钱包兑换到账不能转给别人；跨链同账户转账属于不同账本，允许。 / Same-wallet swaps cannot redirect proceeds; identical accounts across different ledgers are allowed.
    if (const {'swap_exact_in', 'swap_exact_out'}.contains(decoded.action) &&
        decoded.fields['recipient_account_id'] != body.signerAccountId) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("兑换收款账户必须是当前签名账户"),
      );
    }

    if ((body.action == QrActions.cidRebind ||
            body.action == QrActions.selfRebindCidAccountId) &&
        (request.expiresAt ?? 0) <=
            DateTime.now().millisecondsSinceEpoch ~/ 1000) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("二维码已过期，已拒绝签名"),
      );
    }

    // 自助换绑不携带链上期限；二维码会话仍由parseRequest与签名前复核到期时间。 / Self-service binding does not carry an on-chain period; the QR code session is still reviewed by parseRequest and the expiration time before signing.
    if (body.action == QrActions.cidRebind &&
        (decoded.fields['mode'] == 'dual'
            ? decoded.fields['current_account_id'] == body.signerAccountId ||
                decoded.fields['new_account_id'] == body.signerAccountId
            : decoded.fields['current_account_id'] != body.signerAccountId)) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("换绑授权的当前账户与签名账户不一致，已拒绝签名"),
      );
    }

    if (QrActions.isSelfAccountDomainAction(body.action)) {
      final expiry = BigInt.tryParse(decoded.fields['expires_at'] ?? '');
      final signerAllowed = body.action == QrActions.citizenOccupy
          ? [
              if (decoded.fields['expected_binding_revision'] == '0')
                decoded.fields['account_id'],
              ...?decoded.fields['backup_accounts']?.split(' / '),
            ]
              .contains(body.signerAccountId)
          : decoded.fields['new_account_id'] == body.signerAccountId;
      if (!signerAllowed || expiry == null ||
          expiry <= BigInt.from(DateTime.now().millisecondsSinceEpoch ~/ 1000) ||
          !ReviewContext.isGenesisHash(decoded.fields['genesis_hash'])) {
        return OfflineSignVerification(decoded: decoded, status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel, rejectReason: '绑定签名账户、链或授权有效期不符');
      }
    }
    if (QrActions.isChainAction(body.action)) {
      final signingContext = PayloadDecoder.readSigningPayloadContext(
        body.payloadBytes,
      );
      if (signingContext == null) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText(
            "链上交易必须携带完整 SigningPayload，已拒绝裸 call data",
          ),
        );
      }
      if (!ReviewContext.isGenesisHash(signingContext.genesisHash)) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("交易创世哈希格式无效，已拒绝签名"),
        );
      }
      if (!ReviewContext.supportsTransactionVersion(
        signingContext.transactionVersion,
      )) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("交易格式版本不受当前钱包支持，请升级公民钱包"),
        );
      }
      final contextFields = <String, String>{
        // 自助占号的 RuntimeCall 不含账户参数；外层请求指定实际签名/绑定账户。 / RuntimeCall of self-occupying number does not include account parameters; the outer request specifies the actual signature/binding account.
        // signParsedRequest 仍须逐字比较用户所选账户，展示不能代替该校验。 / signParsedRequest still needs to compare the user's selected account word by word, and the display cannot replace the verification.
        if (const {
          'transfer',
          'batch',
          'batch_all',
          'force_batch',
          'crosschain_send',
          'transfer_foreign',
          'swap_exact_in',
          'swap_exact_out',
        }.contains(decoded.action))
          'account_id': body.signerAccountId,
        if (decoded.action == 'self_occupy_cid')
          'account_id': body.signerAccountId,
        // call9的新账户来自交易origin，不能伪造为call参数或展示旧账户。 / The new account of call9 comes from the transaction origin and cannot be forged as a call parameter or display the old account.
        if (decoded.action == 'self_rebind_cid_account_id')
          'new_account_id': body.signerAccountId,
        'genesis_hash': signingContext.genesisHash,
        'spec_version': signingContext.specVersion.toString(),
        'transaction_version': signingContext.transactionVersion.toString(),
      };
      decoded = DecodedPayload(
        action: decoded.action,
        summary: decoded.summary,
        fields: <String, String>{...decoded.fields, ...contextFields},
        reviewFields: <String, String>{
          ...decoded.reviewFields,
          ...contextFields,
        },
      );
    } else {
      // 自定义签名域保留原请求创世哈希，不套用中国链或地址显示网络。 / Preserve the request genesis.
      final payloadGenesisHash = decoded.fields['genesis_hash'];
      if (payloadGenesisHash != null &&
          !ReviewContext.isGenesisHash(payloadGenesisHash)) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("签名载荷创世哈希格式无效，已拒绝签名"),
        );
      }
    }

    if (body.action == QrActions.roleAccess ||
        body.action == QrActions.clearingDecrypt ||
        body.action == QrActions.onchinaConfirm) {
      final field = body.action == QrActions.onchinaConfirm
          ? 'account_id'
          : 'signer_public_key';
      if (decoded.fields[field] != body.signerAccountId ||
          (body.action == QrActions.onchinaConfirm &&
              decoded.fields['expires_at'] != request.expiresAt.toString())) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("授权账户或期限与签名请求不符，已拒绝签名"),
        );
      }
    }
    if (body.action == QrActions.contactsDelete &&
        decoded.fields['account_id'] != body.signerAccountId) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("联系人删除账户与签名请求不一致，已拒绝签名"),
      );
    }
    if (body.action == QrActions.switchDefaultAccount) {
      final payloadSigner = decoded.fields['current_default_account_id'];
      final payloadExpiresAt = int.tryParse(decoded.fields['expires_at'] ?? '');
      if (payloadSigner != body.signerAccountId ||
          payloadExpiresAt != request.expiresAt) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("原默认账户或过期时间与签名请求不一致，已拒绝签名"),
        );
      }
    }
    if (body.action == QrActions.mlsDeviceBind) {
      final payloadSigner = decoded.fields['account_id'];
      final issuedAtMillis = int.tryParse(decoded.fields['issued_at'] ?? '');
      if (payloadSigner != body.signerAccountId ||
          issuedAtMillis == null ||
          request.expiresAt !=
              issuedAtMillis ~/ 1000 + maxQrRequestLifetimeSeconds) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("MLS登记账户或签发时间与签名请求不一致，已拒绝签名"),
        );
      }
    }
    if (body.action == QrActions.squareAccountAction) {
      final payloadSigner = decoded.fields['account_id'];
      final payloadExpiresAt = int.tryParse(decoded.fields['expires_at'] ?? '');
      final envelopeExpiresAt = request.expiresAt;
      final expiryMatches =
          payloadExpiresAt != null &&
          envelopeExpiresAt != null &&
          (payloadExpiresAt == envelopeExpiresAt ||
              payloadExpiresAt == envelopeExpiresAt * 1000);
      if (payloadSigner != body.signerAccountId || !expiryMatches) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("广场动作账户或过期时间与签名请求不一致，已拒绝签名"),
        );
      }
    }
    if (body.action == QrActions.publish ||
        body.action == QrActions.citizenserveCloudflarePublish ||
        body.action == QrActions.nodeDeploy) {
      final payloadExpiresAt = int.tryParse(decoded.fields['expires_at'] ?? '');
      if (payloadExpiresAt != request.expiresAt) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("生产批准过期时间与签名请求不一致，已拒绝签名"),
        );
      }
    }

    final decodedName = GeneratedQrActionRegistry.actionLabelForKey(
      decoded.action,
    );
    if (decodedName == null) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("签名动作缺少中文名称，已拒绝签名"),
      );
    }

    final decodedActionLabel = context.formatText(decodedName);
    final decodedAction = QrActions.fromDecodedAction(decoded.action);
    if (decodedAction == 0) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("签名动作未登记，已拒绝签名"),
      );
    }
    if (decodedAction != body.action) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("签名动作和载荷内容不匹配，已拒绝签名"),
      );
    }

    String? missingField;
    for (final fieldKey in decoded.reviewFields.keys) {
      if (!GeneratedQrActionRegistry.hasFieldLabel(fieldKey)) {
        missingField = fieldKey;
        break;
      }
    }
    if (missingField != null) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: decodedActionLabel,
        rejectReason: context.formatText("签名字段缺少中文名称，已拒绝签名"),
      );
    }

    return OfflineSignVerification(
      decoded: decoded,
      status: SignDecisionStatus.normal,
      actionLabel: decodedActionLabel,
      network: network,
      recipientNetwork: decoded.action == 'crosschain_send'
          ? context.networkByGenesis(decoded.fields['destination_genesis_hash'])
          : network,
    );
  }
}

/// 共同的待签原文。链交易仍交各端账户绑定的V5签名原语处理，域签名按既有金标构造。
/// Shared signing preimage; chain payloads still use each backend's account-bound V5 primitive.
Uint8List qrSigningBytes(
  SignReviewRequest request, {
  required String accountId,
}) {
  if (!RegExp(r'^0x[0-9a-f]{64}$').hasMatch(accountId)) {
    throw const FormatException('签名账户格式无效');
  }
  final action = request.action, payload = request.payloadBytes;
  if (accountId != request.signerAccountId) {
    throw const FormatException('签名请求指定的账户与所选账户不一致');
  }
  if (action == QrActions.login) {
    final id = request.requestId, expires = request.expiresAt;
    if (id == null ||
        !RegExp(r'^[A-Za-z0-9_-]{1,128}$').hasMatch(id) ||
        expires == null ||
        utf8.decode(payload, allowMalformed: false) != 'onchina') {
      throw const FormatException('登录签名请求无效');
    }
    return Uint8List.fromList(
      utf8.encode('QR_V1|2|$id|onchina|$expires|${accountId.substring(2)}'),
    );
  }
  Uint8List message(int tag, Uint8List bytes) =>
      _qrDigest(Uint8List.fromList([0x47, 0x4d, 0x42, tag, ...bytes]));
  if (action == QrActions.topup) {
    return Uint8List.fromList(payload);
  }
  if (action == QrActions.citizenIdentity) {
    return message(0x10, payload);
  }
  if (action == QrActions.cidRebind) {
    return message(0x11, payload);
  }
  if (QrActions.isSelfAccountDomainAction(action)) {
    return message(action == QrActions.citizenOccupy ? 0x12 : 0x1f, payload);
  }
  if (action == QrActions.onchinaConfirm) {
    return message(0x20, payload);
  }
  if (action == QrActions.switchDefaultAccount) {
    return message(0x21, payload);
  }
  if (action == QrActions.mlsDeviceBind) {
    return message(0x1c, payload);
  }
  if (action == QrActions.squareAccountAction) {
    return message(0x1d, payload);
  }
  if (action == QrActions.publish ||
      action == QrActions.citizenserveCloudflarePublish) {
    return message(0x24, payload);
  }
  if (action == QrActions.nodeDeploy) {
    return _qrDigest(
      Uint8List.fromList([
        ...utf8.encode('GMB\u0000TATA_NODE_DEPLOY_V1\u0000'),
        ...payload,
      ]),
    );
  }
  return Uint8List.fromList(payload);
}

Uint8List _qrDigest(Uint8List input) {
  final digest = Blake2bDigest(digestSize: 32)..update(input, 0, input.length);
  final output = Uint8List(32);
  digest.doFinal(output, 0);
  return output;
}

String encodeCc58Address(List<int> account, int prefix) {
  if (account.length != 32 ||
      account.any((b) => b < 0 || b > 255) ||
      prefix < 1 ||
      prefix > 2027) {
    throw const FormatException('无效 CC58 账户或编号');
  }
  final body = <int>[
    if (prefix < 64)
      prefix
    else ...[
      ((prefix & 252) >> 2) | 64,
      (prefix >> 8) | ((prefix & 3) << 6),
    ],
    ...account,
  ];
  final input = Uint8List.fromList([
    0x53,
    0x53,
    0x35,
    0x38,
    0x50,
    0x52,
    0x45,
    ...body,
  ]);
  final hash = Blake2bDigest(digestSize: 64).process(input);
  final bytes = [...body, ...hash.take(2)];
  var number = BigInt.zero;
  for (final byte in bytes) {
    number = (number << 8) | BigInt.from(byte);
  }
  const alphabet = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';
  var result = '';
  while (number > BigInt.zero) {
    result = alphabet[(number % BigInt.from(58)).toInt()] + result;
    number ~/= BigInt.from(58);
  }
  return '1' * bytes.takeWhile((b) => b == 0).length + result;
}
