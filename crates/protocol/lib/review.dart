// App 与钱包共用的离线审阅。 / Shared offline review for the app and wallet.
import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';
import 'package:crypto/crypto.dart';
import 'package:pointycastle/digests/blake2b.dart';
import 'model.dart';
export 'model.dart';

// 公开链资料与地址格式化。 / Public chain metadata and address formatting.
const int maxQrRequestLifetimeSeconds =
    GeneratedQrActionRegistry.maxRequestLifetimeSeconds;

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

/// 静态文案翻译使用有序参数。动态值单独传入。 / Translate static text with ordered arguments. Pass dynamic values separately.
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
  // 不能用地址偏好的默认链替代载荷指定的链，目标与发行链也走同一入口。
  ReviewNetwork? registeredNetwork(String? hash) {
    if (!isGenesisHash(hash)) return null;
    final chain = networkByGenesis(hash);
    return chain?.genesisHash == hash ? chain : null;
  }

  String accountAddress(String value, ReviewNetwork? chain) {
    final prefix = chain?.cc58Format;
    if (prefix == null || !PayloadDecoder._isCanonicalHex32(value)) return value;
    final encoded = encodeAddress(PayloadDecoder._hexToBytes(value), prefix);
    return encoded.isEmpty ? value : encoded;
  }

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

/// 通过核验后的有序展示项。页面按 key 区分角色，不从译文猜字段。
typedef ReviewEntry = ({String key, String label, String value});

/// 离线验签结果。 / Offline verification result.
class OfflineSignVerification {
  const OfflineSignVerification({
    required this.decoded,
    required this.status,
    required this.actionLabel,
    this.rejectReason,
    this.network,
    this.recipientNetwork,
    this.entries = const [],
  });

  /// 拒签结果不提供可签署清单，原始业务字段仍由 decoded 持有。
  final List<ReviewEntry> entries;

  final DecodedPayload? decoded;
  final SignDecisionStatus status;
  final String? actionLabel;
  final String? rejectReason;
  final ReviewNetwork? network;

  /// 按目标链显示地址。未知链保留十六进制。 / Format by destination chain. Use hex when the chain is unknown.
  final ReviewNetwork? recipientNetwork;

  bool get canSign => status == SignDecisionStatus.normal;
}

/// 审阅终态为允许或拒绝，失败原因写入 rejectReason。 / Review either approves or rejects. Store failures in rejectReason.
enum SignDecisionStatus { normal, reject }

class QrActions {
  QrActions._();

  static int _code(String key) =>
      GeneratedQrActionRegistry.actionCodeForKey(key)!;

  static int get login => _code('login');
  static int get topup => _code('topup');
  static int get localRoleApproval => _code('local_role_approval');
  static int get systemAppointmentApproval => _code('system_appointment_approval');
  static int get grandpaKeyApproval => _code('grandpa_key_approval');
  static int get institutionAppointmentApproval => _code('institution_appointment_approval');
  static int get federalRegistryAppointmentApproval => _code('federal_registry_appointment_approval');
  static int get cityRegistryAppointmentApproval => _code('city_registry_appointment_approval');
  static int get publicInstitutionAppointment => _code('appoint_public_institution');
  static int get privateInstitutionAppointment => _code('appoint_private_institution');
  static int get institutionConfigurationApproval => _code('institution_configuration_approval');
  static int get presidentialConfigurationApproval => _code('presidential_configuration_approval');
  static int get presidentialInstitutionConfiguration => _code('configure_presidential_institution');
  static int get citizenPayAuthorize => _code('citizenpay_authorize');
  static int get offbankPay => _code('offbank_pay');
  static int get citizenPayPayoutApproval => _code('citizenpay_payout_approval');
  static int get citizenIdentity => _code('citizen_identity');
  static int get citizenRealName => _code('citizen_real_name');
  static int get citizenOccupy => _code('citizen_occupy');
  static int get citizenRebind => _code('citizen_rebind');
  static int get cidRebind => _code('cid_rebind');
  static int get selfRebindCidAccountId => _code('self_rebind_cid_account_id');
  static int get contactsDelete => _code('contacts_delete');
  static int get mlsDeviceBind => _code('mls_device_bind');
  static int get publish => _code('publish');
  static int get citizenserveCloudflarePublish =>
      _code('citizenserve_cloudflare_publish');
  static int get onstateConfirm => _code('onstate_confirm');
  static int get roleAccess => _code('role_access');
  static int get runtimeUpgradeHash => _code('runtime_upgrade_hash');

  /// 广场冷热签名共用 0x1D 域。 / Hot and cold Square signatures share domain 0x1D.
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
  static int get registerRealNameIdentity => _code('register_real_name_identity');
  static int get updateVotingIdentity => _code('update_voting_identity');
  static int get updateCandidateIdentity => _code('update_candidate_identity');
  static int get revokeIdentity => _code('revoke_identity');
  static int get occupyCid => _code('occupy_cid');
  static int get adminRebindCidAccountId =>
      _code('registrar_rebind_cid');
  static int get revokeCid => _code('revoke_cid');
  static int get proposeRuntimeUpgrade => _code('propose_runtime_upgrade');
  static int get developerDirectUpgrade => _code('developer_direct_upgrade');
  static int get resolutionDestroy => _code('propose_destroy');
  static int get grandpaKeyChange => _code('grandpakey_change');
  static int get emergencyGrandpaKeyChange => _code('emergency_grandpakey_change');
  static int get publicInstitutionClose =>
      _code('propose_close_public_institution');
  static int get publicInstitutionUpdateInfo =>
      _code('update_public_institution_info');
  static int get publicInstitutionAddAccount =>
      _code('add_public_institution_account');
  static int get publicInstitutionGovernance =>
      _code('propose_public_institution_governance');
  static int get publicInstitutionConfiguration =>
      _code('configure_public_institution');
  static int get privateInstitutionClose =>
      _code('propose_close_private_institution');
  static int get privateInstitutionUpdateInfo =>
      _code('update_private_institution_info');
  static int get privateInstitutionAddAccount =>
      _code('add_private_institution_account');
  static int get privateInstitutionGovernance =>
      _code('propose_private_institution_governance');
  static int get privateInstitutionConfiguration =>
      _code('configure_private_institution');
  static int get openOffbank => _code('open_offbank');
  static int get depositOffbank => _code('deposit_offbank');
  static int get withdrawOffbank => _code('withdraw_offbank');
  static int get closeOffbank => _code('close_offbank');
  static int get proposeL2FeeRate => _code('propose_l2_fee_rate');
  static int get registerOffbank => _code('register_offbank');
  static int get updateOffbankEndpoint =>
      _code('update_offbank_endpoint');
  static int get unregisterOffbank => _code('unregister_offbank');
  static int get internalVote => _code('internal_vote');
  static int get jointVote => _code('joint_vote');
  static int get castReferendum => _code('cast_referendum');
  static int get castPopularVote => _code('cast_popular_vote');
  static int get castMutualVote => _code('cast_mutual_vote');

  // 立法院模块 25。 / Legislation pallet 25.
  static int get proposeEnactLaw => _code('propose_enact_law');
  static int get proposeAmendLaw => _code('propose_amend_law');
  static int get proposeRepealLaw => _code('propose_repeal_law');

  // 立法投票模块 26。 / Legislation voting pallet 26.
  static int get castRepresentativeVote => _code('cast_representative_vote');
  static int get castLegislationReferendum => _code('cast_referendum_vote');
  static int get executiveSign => _code('executive_sign');
  static int get overrideSign => _code('override_sign');
  static int get guardVote => _code('guard_vote');

  /// 交易动作码高字节为 pallet，低字节为 call。 / The action code packs pallet in the high byte and call in the low byte.
  static int chain(int palletIndex, int callIndex) =>
      ((palletIndex & 0xff) << 8) | (callIndex & 0xff);

  static bool isChainAction(int action) => action >= 0x0100;

  /// 注册局授权留空 b.u，并在 d 的零值槽填入所选账户。 / Registrar templates leave b.u empty and the wallet fills the zero account slot in d.
  static bool isSelfAccountDomainAction(int action) =>
      action == citizenOccupy || action == citizenRebind;

  static bool isBinaryRaw(int action) =>
      action == roleAccess;

  static bool isRuntimeHashOnly(int action) =>
      GeneratedQrActionRegistry.isHashOnlyAction(action);

  /// 通过公共登记表查找数字动作。 / Resolve numeric actions through the shared registry.
  static String? actionKeyForCode(int action) =>
      GeneratedQrActionRegistry.actionKeyForCode(action);

  static int fromDecodedAction(String action) {
    // 参选身份复用动作 2，等级取自载荷。 / Candidacy reuses action 2 and shows the level from the payload.
    if (action == 'citizen_candidate_identity') {
      return citizenIdentity;
    }
    return GeneratedQrActionRegistry.actionCodeForKey(action) ?? 0;
  }
}

class PalletRegistry {
  const PalletRegistry._();

  // 兑换和跨链坐标取自生成表。 / Swap and cross-chain coordinates come from the generated registry.
  static int get crosschainPallet =>
      GeneratedQrActionRegistry.actionCodeForKey('crosschain_send')! >> 8;
  static int get assetConversionPallet =>
      GeneratedQrActionRegistry.actionCodeForKey('swap_exact_in')! >> 8;

  // 链上交易模块 4。 / Onchain pallet 4.
  static const int onchainPallet = 4;
  static const int transferWithRemarkCall = 0;

  // VoteEngine 负责终态、重试和取消，投票由子模块处理。 / VoteEngine handles finalization, retry, and cancellation. Sub-pallets handle voting.
  static const int votingEnginePallet = 9;

  /// 任何人可触发提案终态执行。 / Anyone can trigger proposal finalization.
  static const int finalizeProposalCall = 3;

  /// 手动重试已通过提案。 / Retry an approved proposal.
  static const int retryPassedProposalCall = 4;

  /// 取消已通过但无法执行的提案。 / Cancel an approved proposal that cannot execute.
  static const int cancelPassedProposalCall = 5;

  // 公民身份模块 10。 / Identity pallet 10.
  static const int identityPallet = 10;

  /// 登记投票身份。 / Register voting identity.
  static const int registerVotingIdentityCall = 0;

  /// 升级参选身份。 / Upgrade to candidate identity.
  static const int upgradeToCandidateIdentityCall = 1;

  /// 更新投票身份。 / Update voting identity.
  static const int updateVotingIdentityCall = 2;

  /// 更新参选身份。 / Update candidate identity.
  static const int updateCandidateIdentityCall = 3;

  /// 注销身份。 / Revoke identity.
  static const int revokeIdentityCall = 4;

  /// 绑定账户签完整交易并自付占号费。 / The binding account signs the full reservation and pays the fee.
  static const int selfOccupyCidCall = 5;

  /// 代办占号由新账户签授权，注册局管理员签外层交易。 / The new account signs the authorization. The registrar signs the outer transaction.
  static const int occupyCidCall = 6;

  /// 注册局按辖区为 CID 换绑钱包。 / Registrars rebind CID wallets within their jurisdiction.
  static const int adminRebindCidAccountIdCall = 7;

  /// 注册局签署 CID 吊销交易，被吊销号码永久保留。 / A registrar signs the revocation. Revoked numbers stay reserved.
  static const int revokeCidCall = 8;

  /// 自助换绑由新账户签交易，Runtime 另验旧账户授权。 / The new account signs the transaction. Runtime separately verifies the old account.
  static const int selfRebindCidAccountIdCall = 9;

  // 内部投票模块 20，管理员每人一票。 / InternalVote pallet 20 gives each administrator one vote.
  static const int internalVotePallet = 20;

  /// 投出内部表决票。 / Cast an internal vote.
  static const int internalVoteCall = 0;

  // 联合投票模块 21，负责机构岗位表决。 / JointVote pallet 21 covers institutional role voting.
  static const int jointVotePallet = 21;

  /// 按机构岗位参与联合投票。 / Cast a joint role vote.
  static const int jointVoteCall = 0;

  /// 公投以签名账户查询公民身份。 / Resolve referendum citizenship by signer account.
  static const int castReferendumCall = 4;

  // 人口快照随提案创建，保留调用号 2。 / Creation captures the population snapshot. Call 2 stays reserved.

  // 公民投票模块 22，负责公投、普选和互选。 / CitizenVote pallet 22 handles referendums, popular elections and mutual elections.
  static const int citizenVotePallet = 22;

  /// 投出公民普选票。 / Cast a popular-election vote.
  static const int castPopularVoteCall = 2;

  /// 投出岗位互选票。 / Cast a mutual-election vote.
  static const int castMutualVoteCall = 3;

  // 业务模块创建提案。模块 20 表决，模块 9 重试或取消。 / Business pallets propose, pallet 20 votes, and pallet 9 retries or cancels.

  // 多签转账模块 17，保留调用号 3、4、5。 / Multisig pallet 17 reserves calls 3, 4, and 5.
  static const int multisigPallet = 17;

  // 协议升级模块 12。 / Upgrade pallet 12.
  static const int upgradePallet = 12;
  static const int proposeRuntimeUpgradeCall = 0;
  static const int developerDirectUpgradeCall = 2;

  // 公权与私权实体分别使用模块 30 和 31。 / Public and private entities use pallets 30 and 31.
  static const int publicEntityPallet = 30;
  static const int privateEntityPallet = 31;
  static const int proposeCloseInstitutionCall = 6;

  static const int updateInstitutionInfoCall = 1;
  static const int addInstitutionAccountCall = 5;
  static const int proposeInstitutionGovernanceCall = 4;

  /// 普通机构的权限与阈值规则。 / Authority and threshold rules for ordinary institutions.
  static const int configureInstitutionCall = 3;

  // 个人多签模块 7。普通阈值为 1 至成员数，开户须全员通过。 / Personal multisig pallet 7 allows thresholds from one to the member count and requires unanimity to open.
  static const int personalPallet = 7;
  static const int proposeCreatePersonalCall = 0;
  static const int proposeClosePersonalCall = 3;

  static const int proposePersonalAdminSetChangeCall = 1;
  // 个人成员变更归个人多签模块。 / Personal multisig owns member changes.

  // 销毁模块 13，调用号 1 保留。 / Destroy pallet 13 reserves call 1.
  static const int destroyPallet = 13;
  static const int proposeDestroyCall = 0;

  static bool isPersonalAdminSetChangeCall(int palletIndex, int callIndex) {
    return palletIndex == personalPallet &&
        callIndex == proposePersonalAdminSetChangeCall;
  }

  // 系统岗位及 GRANDPA 密钥管理。 / System-role and GRANDPA key management.
  static const int managePallet = 15;

  // 矿工用 PoW 热钥绑定奖励账户，冷钱包拒签模块 6 的绑定请求。 / Miners bind reward accounts with their PoW hot key. Cold wallets reject pallet 6 binding requests.

  // 决议发行模块 8。 / ResolutionIssue pallet 8.
  static const int resolutionIssuePallet = 8;
  static const int proposeIssuanceCall = 0;

  // 立法院模块 25 发起立法、修法和废法。 / Legislation pallet 25 proposes laws, amendments, and repeals.
  static const int legislationPallet = 25;
  static const int proposeEnactLawCall = 0;
  static const int proposeAmendLawCall = 1;
  static const int proposeRepealLawCall = 2;

  // 立法投票模块 26，负责表决、公投、签署、会签和护宪终审。 / LegislateVote pallet 26 handles votes, referendums, signatures, cosignatures, and review.
  static const int legislateVotePallet = 26;
  // 特别案创建时生成快照，调用号 0 保留。 / Special proposals capture a snapshot at creation. Call 0 stays reserved.
  static const int castRepresentativeVoteCall = 1;
  static const int castLegislationReferendumCall = 2;
  static const int executiveSignCall = 3;
  static const int overrideSignCall = 4;
  static const int guardVoteCall = 5;

  // L2 清算模块 19。
  static const int offbankPallet = 19;
  static const int openOffbankCall = 0;
  static const int depositCall = 1;
  static const int withdrawCall = 2;
  static const int closeOffbankCall = 3;
  static const int settleCall = 4;
  static const int proposeL2FeeRateCall = 5;
  static const int setMaxL2FeeRateCall = 6;
  static const int registerOffbankCall = 7;
  static const int updateOffbankEndpointCall = 8;
  static const int unregisterOffbankCall = 9;

  // 冷钱包拒签未登记的 Revive 请求。 / Cold wallets reject unregistered Revive requests.

}


/// 镜像链端机构码，供冷钱包离线分类。三字符码右补零至四字节。 / Mirror Runtime institution codes for offline review. Pad three-character codes to four bytes.
class InstitutionCode {
  const InstitutionCode._();
  // 治理机构码。 / Governance institution codes.
  /// 国家储委会。 / National Reserve Committee.
  static const List<int> nrc = [78, 82, 67, 0];

  /// 省储委会。 / Provincial Reserve Committee.
  static const List<int> prc = [80, 82, 67, 0];

  /// 省储行。 / Provincial Reserve Bank.
  static const List<int> prb = [80, 82, 66, 0];

  /// 个人多签 PMUL 不发 CID。 / Personal multisig PMUL has no CID.
  static const List<int> pmul = [80, 77, 85, 76];
  /// 读取前四字节并去掉尾部零。 / Read the first four bytes and strip trailing zeros.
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

  /// 机构码补零或截断为四字节。 / Pad or truncate the institution code to four bytes.
  static List<int> codeBytes(String code) {
    final raw = utf8.encode(code.toUpperCase());
    final out = Uint8List(4);
    for (var i = 0; i < 4 && i < raw.length; i++) {
      out[i] = raw[i];
    }
    return out;
  }

  /// 88 个公权法人码。 / The 88 public legal entity codes.
  static const Set<String> _publicLegalCodes = <String>{
    // A 组国家级。 / Group A, national.
    'PRS', 'FSC', 'FIB', 'FSS', 'FPR', 'FRG', 'MFA', 'MDF',
    'ARM', 'NAV', 'AIR', 'SPF', 'JOS', 'ARC', 'NVC', 'AFC',
    'SFC', 'MHS', 'NGB', 'NGC', 'MCW', 'FDA', 'MHU', 'MAG',
    'MCM', 'MFT', 'MEN', 'MTR', 'NLG', 'NSN', 'NRP', 'NJD',
    'NSP', 'FAC', 'FAU', 'FIV', 'NED', 'NRC',
    // B 组省级。 / Group B, provincial.
    'PGV', 'PLG', 'PSN', 'PRP', 'PJD', 'PSP', 'PRC', 'PRB',
    'PDF', 'PHS', 'PCW', 'PHU', 'PAG', 'PCM', 'PFT', 'PEN',
    'PTR',
    // C 组市级。 / Group C, city.
    'CGOV', 'CLEG', 'CSUP', 'CJUD', 'CEDU', 'CSLF', 'CDEF', 'CHSC', 'CCWF',
    'CHUD', 'CAGR', 'CCOM', 'CFIN', 'CENR', 'CTRN', 'CREG', 'CPOL',
    // D 组镇级。 / Group D, town.
    'TGOV', 'TCWF', 'THUD', 'TAGR', 'TFIN', 'TDEF', 'THSC', 'TCOM', 'TENR',
    'TTRN', 'TPOL', 'TSLF', 'TSUP', 'TJUD',
    // 公立大学和学校。 / Public universities and schools.
    'GUN', 'GSCH',
  };

  /// 9 个私权法人码。 / The nine private legal entity codes.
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

  /// 3 个非法人码。 / The three unincorporated entity codes.
  static const Set<String> _unincorporatedCodes = <String>{
    'SFGT',
    'SFGP',
    'UNIN',
  };
  /// 识别固定治理机构。 / Identify fixed-governance institutions.
  static bool isFixedGovernance(String code) {
    return code == 'NRC' ||
        code == 'PRC' ||
        code == 'PRB' ||
        code == 'FRG' ||
        code == 'NJD';
  }

  /// 识别个人多签码 PMUL。 / Identify personal multisig code PMUL.
  static bool isPersonal(String code) {
    return code == 'PMUL';
  }

  /// 识别公权法人。 / Identify public legal entities.
  static bool isPublicLegal(String code) => _publicLegalCodes.contains(code);

  /// 识别私权法人。 / Identify private legal entities.
  static bool isPrivateLegal(String code) => _privateLegalCodes.contains(code);

  /// 识别非法人。 / Identify unincorporated entities.
  static bool isUnincorporated(String code) =>
      _unincorporatedCodes.contains(code);

  /// 机构账户包含公权、私权和非法人类型，固定治理机构另行处理。 / Institution accounts include public, private, and unincorporated entities. Fixed governance is handled separately.
  static bool isInstitution(String code) {
    if (isFixedGovernance(code)) {
      return false;
    }
    return isPublicLegal(code) ||
        isPrivateLegal(code) ||
        _unincorporatedCodes.contains(code);
  }

  /// 动态阈值适用于注册机构账户和个人多签。 / Dynamic thresholds apply to registered institution accounts and personal multisig.
  static bool isRegisteredMultisig(String code) {
    return isPersonal(code) || isInstitution(code);
  }

  /// 优先显示固定治理及个人多签中文名，其他类型显示原码。 / Display Chinese labels for fixed governance and personal multisig, otherwise the code.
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

/// 离线解码结果供审阅和 QR 动作交叉校验。 / Offline decoded fields support review and QR action validation.
class DecodedPayload {
  const DecodedPayload({
    required this.action,
    required this.summary,
    required this.fields,
    Map<String, String>? reviewFields,
  }) : reviewFields = reviewFields ?? fields;

  /// 动作标识。 / Action identifier.
  final String action;

  /// 审阅摘要。 / Review summary.
  final String summary;

  /// 用于独立校验的原始字段。 / Raw fields for independent validation.
  final Map<String, String> fields;

  /// 界面将账户字段显示为 CC58，公钥和哈希字段保留十六进制。 / Display account fields in CC58 and preserve hex for public keys and hashes.
  final Map<String, String> reviewFields;
}

/// SigningPayload 尾部声明链身份和编码版本。 / The SigningPayload tail declares chain identity and encoding versions.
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

/// 注册局授权模板用 32 字节零值表示待填账户。须先完整解码再原位填入。 / Registrar templates use a 32-byte zero account slot. Decode the entire template before replacing it in place.
class DecodedCidAccountAuthorizationTemplate {
  DecodedCidAccountAuthorizationTemplate._({
    required Uint8List payload,
    required this.genesisHash,
    required this.cidNumber,
    required this.currentAccountId,
    required this.authorizedAccounts,
    required this.expiresAt,
  }) : _payload = Uint8List.fromList(payload);

  final Uint8List _payload;
  final String genesisHash;
  final String cidNumber;
  final String? currentAccountId;
  final List<String> authorizedAccounts;
  final int expiresAt;

  /// 仅返回原始授权。所选钱包必须出现在授权的签名者名单中。
  Uint8List? materialize(Uint8List accountId) {
    if (accountId.length != 32 ||
        !authorizedAccounts.contains(PayloadDecoder._bytesToLowerHex(accountId))) {
      return null;
    }
    return Uint8List.fromList(_payload);
  }
}

/// 个人多签按账户授权和去重，姓名仅供审阅。 / Personal multisig authorizes and deduplicates by account. Names are for review.
typedef _DecodedAdminPerson = ({
  Uint8List accountBytes,
  String accountId,
  String familyName,
  String givenName,
});

/// 读取 SigningPayload 开头的 SCALE 调用并生成审阅字段。未知调用返回 null。 / Decode the SCALE call at the start of SigningPayload. Return null for unknown calls.
class PayloadDecoder {
  /// CC58 地址前缀。 / CC58 address prefix.
  // 解码上下文独立于地址显示偏好。 / Decode independently of display preferences.
  static final Object _contextKey = Object();
  static ReviewContext get _context =>
      Zone.current[_contextKey] as ReviewContext;
  static ReviewNetwork? get _network => _context.network;
  static String get _unit => _network?.tokenSymbol == 'GMB'
      ? _text('元')
      : (_network?.tokenSymbol ?? _text('原生资产'));
  static String _text(String message, [List<String> values = const []]) =>
      _context.formatText(message, values);
  static String _address(List<int> account) => _context.accountAddress(
      _bytesToLowerHex(Uint8List.fromList(account)), _network);

  /// 固定文案取自生成表，解码器提供动态字段。 / Fixed labels come from the generated table. The decoder provides dynamic fields.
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

  /// 完整 SigningPayload 从 pallet 和 call 字节开始，无法解码则拒签。 / SigningPayload starts with pallet and call bytes. Reject undecodable payloads.
  // 固定槽位与 Rust 协议原语及 binary.json 金标一致。 / Fixed offsets match the Rust protocol primitives and binary.json vectors.

  /// 与链端共用的 GMB 域前缀。 / GMB domain prefix shared with Runtime.
  static const _gmbPrefix = [0x47, 0x4D, 0x42]; // GMB 的 ASCII 字节 / ASCII bytes of GMB

  /// GMB 加标签共四字节。 / GMB and its tag total four bytes.
  static const _binaryPrefixLen = 4;

  /// CID 固定槽为 32 字节。 / The CID slot is 32 bytes.
  static const _institutionCidSlotLen = 32;

  /// 岗位授权载荷长度。 / Role authorization payload length.
  static const _roleAccessPayloadLen =
      _binaryPrefixLen + _institutionCidSlotLen + 4 + 1 + 32 + 8 + 16;

  /// 岗位授权标签。 / Role authorization tag.
  static const _opSignRoleAccess = 0x18;

  /// 岗位授权前缀为 GMB 加 0x18。 / Role authorization uses GMB plus 0x18.
  static final _roleAccessPrefix = Uint8List.fromList([
    ..._gmbPrefix,
    _opSignRoleAccess,
  ]);

  // JSON 域只标识链上中国操作。完整 UTF-8 载荷按 0x20 域哈希后签署。 / The JSON domain identifies OnState operations. Sign the full UTF-8 payload under hash domain 0x20.
  static const String _onstateConfirmActionDomain = 'onstate_admin_governance';

  static DecodedPayload? _decodeContactsDelete(Uint8List raw) {
    try {
      final text = utf8.decode(raw);
      final data = jsonDecode(text);
      if (data is! Map<String, dynamic> ||
          data.length != 5 ||
          data['scope'] != 'citizenapp.contacts.delete.v1' ||
          data['cid_number'] is! String ||
          data['account_id'] is! String ||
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
    // 先尝试解码链下授权。 / Try off-chain authorizations first.
    try {
      final raw = _hexToBytes(payloadHex);
      if (expectedAction == 'citizenpay_authorize' || expectedAction == 'offbank_pay') {
        return _mandate(raw, expectedAction!);
      }
      final adminAction = _decodeOnstateConfirmAction(raw);
      if (adminAction != null) {
        return adminAction;
      }
      // 先核对登记动作，再解码没有 pallet 和 call 前缀的授权。 / Match the registered action before decoding authorizations without pallet and call bytes.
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
      if (expectedAction == 'system_appointment_approval') {
        return _decodeSystemAppointment(raw, approval: true);
      }
      if (expectedAction == 'offbank_key_change') {
        return _decodeOffbankKeyChange(raw);
      }
      if (expectedAction == 'offbank_exit') {
        return _decodeUnregisterOffbank(raw, approval:true);
      }
      if (expectedAction == 'offbank_endpoint') {
        return _decodeUpdateOffbankEndpoint(raw, approval: true);
      }
      if (expectedAction == 'offbank_approval') {
        return _decodeRegisterOffbank(raw, approval: true);
      }
      if (expectedAction == 'grandpa_key_approval') {
        return _decodeGrandpaApproval(raw);
      }
      if (expectedAction == 'self_registration_approval') {
        return _decodeSelfRegistrationApproval(raw);
      }
      if (expectedAction == 'residence_approval' ||
          expectedAction == 'registration_approval') {
        return _decodeRegistrationChange(raw,
            institution: expectedAction == 'registration_approval', approval: true);
      }
      if (expectedAction == 'institution_appointment_approval') {
        return _decodeInstitutionAppointment(raw, approval: true);
      }
      if (expectedAction == 'federal_registry_appointment_approval') {
        return _decodeInstitutionAppointment(raw, approval: true, federal: true);
      }
      if (expectedAction == 'city_registry_appointment_approval') {
        return _decodeInstitutionAppointment(raw, approval: true, municipal: true);
      }
      if (expectedAction == 'local_role_approval') {
        return _decodeLocalRoleApproval(raw);
      }
      if (expectedAction == 'institution_configuration_approval') {
        return _decodeInstitutionConfiguration(raw, approval: true);
      }
      if (expectedAction == 'presidential_configuration_approval') {
        return _decodeInstitutionConfiguration(raw, approval: true, isPublic: true, presidential: true);
      }
      if (expectedAction == 'citizenpay_payout_approval') {
        return _decodeCitizenPayPayout(raw, approval: true);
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
      if (raw.length == _roleAccessPayloadLen &&
          _hasPrefix(raw, _roleAccessPrefix)) {
        return _decodeRoleAccess(raw);
      }
      if (expectedAction == 'citizen_real_name' ||
          _hasPrefix(raw, utf8.encode('CID_REAL_NAME_V1'))) {
        return _decodeRealNameIdentity(raw, authorization: true);
      }
      final citizenIdentity = _decodeCitizenIdentityPayload(raw);
      if (citizenIdentity != null) {
        return citizenIdentity;
      }
    } catch (_) {
    }

    // 解析失败或动作不匹配即拒签。 / Reject decoding failures and action mismatches.
    try {
      final bytes = _hexToBytes(payloadHex);
      if (bytes.length < 2) {
        return null;
      }

      final palletIndex = bytes[0];
      final callIndex = bytes[1];

      // 使用注册表中的资产动作坐标。 / Use asset action coordinates from the registry.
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

      // 跨链动作坐标由公共注册表提供。 / The shared registry provides cross-chain coordinates.
      if (registeredAction == 'start_institution_payment' ||
          registeredAction == 'sign_institution_payment') {
        return _decodeInstitutionPayment(bytes, registeredAction!);
      }
      if (registeredAction == 'citizenpay_orgout' || registeredAction == 'sign_org_payout') {
        return _decodeCitizenPayOrgout(bytes, signing: registeredAction == 'sign_org_payout');
      }
      if (registeredAction == 'citizenpay_perout') {
        return _decodeCitizenPayPayout(bytes, approval: false);
      }
      if (registeredAction == 'citizenpay_once') {
        return _decodeCitizenPay(bytes);
      }

      if (registeredAction == 'crosschain_send' ||
          registeredAction == 'transfer_foreign') {
        return _decodeNationalTransfer(bytes, registeredAction!);
      }
      if (registeredAction == 'swap_exact_in' ||
          registeredAction == 'swap_exact_out') {
        return _decodeNationalSwap(bytes, registeredAction!);
      }

      // 带备注转账。 / Transfer with a remark.
      if (palletIndex == PalletRegistry.onchainPallet &&
          callIndex == PalletRegistry.transferWithRemarkCall) {
        return _decodeTransferWithRemark(bytes);
      }

      // 内部投票模块 20。 / InternalVote pallet 20.
      if (palletIndex == PalletRegistry.internalVotePallet &&
          callIndex == PalletRegistry.internalVoteCall) {
        return _decodeInternalVote(bytes);
      }

      // 联合机构表决。 / Joint institutional voting.
      if (palletIndex == PalletRegistry.jointVotePallet) {
        if (callIndex == PalletRegistry.jointVoteCall) {
          return _decodeJointVote(bytes);
        }
      }

      // 公民公投、普选及岗位互选。 / Citizen referendums, popular elections and mutual elections.
      if (palletIndex == PalletRegistry.citizenVotePallet) {
        if (callIndex == PalletRegistry.castReferendumCall) {
          return _decodeCastReferendum(bytes);
        }
        if (callIndex == PalletRegistry.castPopularVoteCall) {
          return _decodeCastPopularVote(bytes);
        }
        if (callIndex == PalletRegistry.castMutualVoteCall) {
          return _decodeCastMutualVote(bytes);
        }
      }

      // 提案终态、重试和取消。 / Proposal finalization, retry, and cancellation.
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

      // 公民身份和 CID 办理。 / Citizenship and CID operations.
      if (palletIndex == PalletRegistry.identityPallet) {
        if (callIndex == PalletRegistry.selfOccupyCidCall || callIndex == 11) {
          return _decodeBindCall(bytes, existing: callIndex == 11);
        }
        if (callIndex == PalletRegistry.selfRebindCidAccountIdCall || callIndex == 10) {
          return _decodeSelfRebindCidAccountId(bytes, dual: callIndex == 10);
        }
        if (callIndex == 12) {
          return _decodeRealNameIdentity(bytes, authorization: false);
        }
        if (callIndex == 13) {
          return _decodeRegistrationChange(bytes, institution: false, approval: false);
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



      // 升级二维码只接受 32 字节待签摘要。用户须核对摘要。 / Upgrade QR accepts only a 32-byte digest. The user must verify it.

      // 公权与私权实体的生命周期调用。 / Lifecycle calls for public and private entities.
      if (palletIndex == PalletRegistry.publicEntityPallet ||
          palletIndex == PalletRegistry.privateEntityPallet) {
        final isPublic = palletIndex == PalletRegistry.publicEntityPallet;
        final entityLabel = isPublic ? _text("公权机构") : _text("私权机构");
        final closeAction = isPublic
            ? 'propose_close_public_institution'
            : 'propose_close_private_institution';
        if (callIndex == PalletRegistry.proposeCloseInstitutionCall) {
          // 机构关闭包含额外参数，使用独立解码器。 / Institution closure carries extra fields and uses its own decoder.
          return _decodeProposeCloseInstitution(
            bytes,
            action: closeAction,
            entityLabel: entityLabel,
          );
        }
        if (callIndex == PalletRegistry.updateInstitutionInfoCall) {
          if (!isPublic) {
            return _decodeRegistrationChange(bytes, institution: true, approval: false);
          }
          return _decodeUpdateInstitutionInfo(
            bytes,
            action: 'update_public_institution_info',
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
        if (callIndex == 2) {
          final action = isPublic ? 'appoint_public_institution' : 'appoint_private_institution';
          if (expectedAction != null && expectedAction != action) return null;
          return _decodeInstitutionAppointment(bytes, approval: false, isPublic: isPublic);
        }
        if (isPublic && callIndex == 7) {
          if (expectedAction != null && expectedAction != 'configure_presidential_institution') return null;
          return _decodeInstitutionConfiguration(bytes, approval: false, isPublic: true, presidential: true);
        }
        if (!isPublic && callIndex == 7) {
          if (expectedAction != null && expectedAction != 'self_registration') return null;
          return _decodeSelfRegistration(bytes);
        }
        if (callIndex == PalletRegistry.configureInstitutionCall) {
          final action = isPublic
              ? 'configure_public_institution'
              : 'configure_private_institution';
          if (expectedAction != null && expectedAction != action) {
            return null;
          }
          return _decodeInstitutionConfiguration(bytes, approval: false, isPublic: isPublic);
        }
        if (callIndex == 0) {
          final action = isPublic ? 'register_public_institution' : 'register_private_institution';
          if (expectedAction != null && expectedAction != action) return null;
          return _decodeInstitutionRegistration(bytes, action, isPublic: isPublic);
        }
      }

      if (palletIndex == PalletRegistry.personalPallet) {
        final operation = switch (callIndex) {
          0 || 1 || 2 || 3 => _decodePersonalOperation(bytes),
          4 => _decodePersonalConfirmation(bytes, retry: false),
          5 => _decodePersonalOperationEnd(bytes, cancel: false),
          6 => _decodePersonalConfirmation(bytes, retry: true),
          7 => _decodePersonalOperationEnd(bytes, cancel: true),
          _ => null,
        };
        if (operation == null) return null;
        final fee = {
          'operation_fee_yuan': '${_fenToYuan(_transferFee(BigInt.zero, false))} $_unit',
        };
        return DecodedPayload(
          action: operation.action,
          summary: operation.summary,
          fields: {...operation.fields, ...fee},
          reviewFields: {...operation.reviewFields, ...fee},
        );
      }

      // 决议发行创建时由投票引擎冻结人口快照。 / The engine freezes the population snapshot when an issuance proposal is created.
      if (palletIndex == PalletRegistry.resolutionIssuePallet) {
        if (callIndex == PalletRegistry.proposeIssuanceCall) {
          return _decodeProposeResolutionIssuance(bytes);
        }
      }

      // 销毁执行由统一重试入口触发。 / The shared retry action executes destruction.
      if (palletIndex == PalletRegistry.destroyPallet) {
        if (callIndex == PalletRegistry.proposeDestroyCall) {
          return _decodeProposeDestroy(bytes);
        }
      }

      if (palletIndex == PalletRegistry.managePallet) {
        return switch (callIndex) {
          0 || 1 => _decodeSystemAppointment(bytes, approval: false),
          2 => _decodeGrandpaKeyChange(bytes, emergencyRecovery: false),
          3 => _decodeGrandpaKeyChange(bytes, emergencyRecovery: true),
          _ => null,
        };
      }

      // L2 清算调用。
      if (palletIndex == PalletRegistry.offbankPallet) {
        if (callIndex <= PalletRegistry.closeOffbankCall) {
          return _decodeOffbankAccount(bytes);
        }
        if (callIndex == PalletRegistry.settleCall) {
          return _decodeSettlement(bytes);
        }
        if (callIndex == PalletRegistry.registerOffbankCall) {
          return _decodeRegisterOffbank(bytes);
        }
        if (callIndex == PalletRegistry.updateOffbankEndpointCall) {
          return _decodeUpdateOffbankEndpoint(bytes);
        }
        if (callIndex == PalletRegistry.unregisterOffbankCall) {
          return _decodeUnregisterOffbank(bytes);
        }
        if (callIndex == PalletRegistry.proposeL2FeeRateCall) {
          return _decodeProposeL2FeeRate(bytes);
        }
        if (callIndex == 10) {
          final bank = _readCidNumber(bytes, 2);
          if (bank == null || !_validOffbankCid(bank.$1) ||
              bank.$2 + 64 > bytes.length ||
              (bank.$2 + 64 != bytes.length && !_hasValidSigningTail(bytes, bank.$2 + 64))) return null;
          final registration = bytes.sublist(bank.$2, bank.$2 + 32);
          final authorization = bytes.sublist(bank.$2 + 32, bank.$2 + 64);
          if (registration.every((byte) => byte == 0) ||
              authorization.every((byte) => byte == 0)) return null;
          return DecodedPayload(action: 'revoke_offbank', summary: _text('撤销资金授权'),
            fields: {'offbank_cid_number': bank.$1, 'authorization_id': _bytesToLowerHex(authorization)});
        }
      }

      // 注册局地址调用。 / Registry address calls.

      // 审阅立法、修法和废法的 SCALE 载荷。 / Review SCALE payloads for legislation, amendments, and repeals.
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

      // 立法表决使用提案号和赞成标记，人口范围由引擎推导。 / Legislative votes use a proposal ID and approval flag. The engine derives voter scope.
      if (palletIndex == PalletRegistry.legislateVotePallet) {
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

  /// 离线审阅使用产品附带的付款配置。 / Offline review uses the payment configuration shipped with the product.
  static DecodedPayload? _decodeTopup(Uint8List raw) {
    const keys = [
      'service_origin',
      'genesis_hash',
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
        !ReviewContext.isGenesisHash(values['genesis_hash']) ||
        !RegExp(r'^0x[0-9a-f]{64}$').hasMatch(values['account_id']!) ||
        !RegExp(r'^[0-9a-f]{64}$').hasMatch(values['recovery_hash']!)) {
      return null;
    }
    // 稳定币合约取自公民服务端公开付款配置。 / Stablecoin contracts come from the public CitizenServe payment configuration.
    const rails = [
      [
        'USDC',
        'ethereum',
        '0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48',
        '6',
        '0x5ce9b56b9d1812a7cf29841e21756f09ca7d223b',
      ],
      [
        'USDT',
        'ethereum',
        '0xdac17f958d2ee523a2206206994597c13d831ec7',
        '6',
        '0x5ce9b56b9d1812a7cf29841e21756f09ca7d223b',
      ],
    ];
    final catalog = [
      'CitizenServe Topup Config',
      'service_origin=${values['service_origin']}',
      'genesis_hash=${values['genesis_hash']}',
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

  /// 动作 0x1C 审阅设备授权和账号找回。 / Domain 0x1C reviews device authorization and account recovery.
  static DecodedPayload? _decodeMlsDeviceBind(Uint8List bytes) {
    if (bytes.isEmpty) return null;
    if (bytes.first == 1) return _decodeServiceUserLookup(bytes);
    if (bytes.first != 2) return null;
    final cid = _readCidNumber(bytes, 1);
    if (cid == null) return null;
    final chain = _readStrictBoundedUtf8(bytes, cid.$2, maxLength: 128);
    if (chain == null ||
        !RegExp(r'^[A-Za-z0-9_.-]{1,128}$').hasMatch(chain.$1) ||
        chain.$2 + 32 > bytes.length) {
      return null;
    }
    final genesisEnd = chain.$2 + 32;
    final account = _readStrictBoundedUtf8(bytes, genesisEnd, maxLength: 66);
    final hex32 = RegExp(r'^0x[0-9a-f]{64}$');
    if (account == null || !hex32.hasMatch(account.$1)) return null;
    final key = _readStrictBoundedUtf8(bytes, account.$2, maxLength: 66);
    if (key == null || !hex32.hasMatch(key.$1)) return null;
    final service = _readStrictBoundedUtf8(bytes, key.$2, maxLength: 268);
    if (service == null || service.$2 + 41 > bytes.length) return null;
    final origin = Uri.tryParse(service.$1);
    if (origin == null || origin.scheme != 'https' ||
        !origin.hasAuthority || origin.origin != service.$1) {
      return null;
    }
    final expiryOffset = service.$2 + 32;
    final expiresAt = _readU64Le(bytes, expiryOffset);
    if (expiresAt <= 0 || expiresAt > 9007199254740991) return null;
    final flag = bytes[expiryOffset + 8];
    final receiptOffset = expiryOffset + 9;
    if ((flag != 0 && flag != 1) || bytes.length != receiptOffset + flag * 96) {
      return null;
    }
    final fields = <String, String>{
      'cid_number': cid.$1,
      'chain_id': chain.$1,
      'genesis_hash': _bytesToLowerHex(bytes.sublist(chain.$2, genesisEnd)),
      'account_id': account.$1,
      'public_key': key.$1,
      'service_origin': service.$1,
      'expires_at': expiresAt.toString(),
      if (flag == 1) ...{
        'transaction_hash': _bytesToLowerHex(bytes.sublist(receiptOffset, receiptOffset + 32)),
        'block_hash': _bytesToLowerHex(bytes.sublist(receiptOffset + 32, receiptOffset + 64)),
        'transaction_signer': _bytesToLowerHex(bytes.sublist(receiptOffset + 64)),
      },
    };
    return DecodedPayload(
      action: 'mls_device_bind',
      summary: _text("登记 {arg0} 的本机MLS公钥", [cid.$1]),
      fields: fields,
      reviewFields: fields,
    );
  }

  static DecodedPayload? _decodeServiceUserLookup(Uint8List bytes) {
    final chain = _readStrictBoundedUtf8(bytes, 1, maxLength: 128);
    if (chain == null || !RegExp(r'^[A-Za-z0-9_.-]{1,128}$').hasMatch(chain.$1) ||
        chain.$2 + 32 > bytes.length) {
      return null;
    }
    final genesisHash = _bytesToLowerHex(bytes.sublist(chain.$2, chain.$2 + 32));
    final account = _readStrictBoundedUtf8(bytes, chain.$2 + 32, maxLength: 66);
    if (account == null || !RegExp(r'^0x[0-9a-f]{64}$').hasMatch(account.$1)) return null;
    final service = _readStrictBoundedUtf8(bytes, account.$2, maxLength: 255);
    if (service == null || service.$2 + 40 != bytes.length) return null;
    final origin = Uri.tryParse(service.$1);
    if (origin == null || origin.scheme != 'https' || !origin.hasAuthority || origin.origin != service.$1) return null;
    final issuedAt = _readU64Le(bytes, service.$2);
    if (issuedAt <= 0) return null;
    final fields = <String, String>{
      'chain_id': chain.$1,
      'genesis_hash': genesisHash,
      'account_id': account.$1,
      'service_origin': service.$1,
      'issued_at': issuedAt.toString(),
    };
    return DecodedPayload(
      action: 'mls_device_bind',
      summary: _text('找回公民 App 服务端账号'),
      fields: fields,
      reviewFields: fields,
    );
  }

  /// 广场注销授权含动作、账户、挑战和期限。 / Square account deletion binds the action, account, challenge, and expiry.
  static DecodedPayload? _decodeSquareAccountAction(Uint8List bytes) {
    var offset = 0;
    final action = _readStrictBoundedUtf8(bytes, offset, maxLength: 64);
    if (action == null || action.$1 != 'delete_account') {
      return null;
    }
    offset = action.$2;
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
      'expires_at': expiresAt.toString(),
    };
    return DecodedPayload(
      action: 'square_account_action',
      summary: _text("{arg0}（账户 {arg1}）", [
        '注销用户',
        (account.$1).toString(),
      ]),
      fields: fields,
      reviewFields: <String, String>{...fields, 'action_type': '注销用户'},
    );
  }

  static DecodedPayload? _decodeOnstateConfirmAction(Uint8List raw) {
    try {
      final text = utf8.decode(raw);
      final value = jsonDecode(text);
      if (value is! Map<String, dynamic> ||
          value.length != 12 ||
          jsonEncode(value) != text ||
          value['domain'] != _onstateConfirmActionDomain ||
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
        'action_type': _onstateConfirmActionLabel(actionType),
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
        action: 'onstate_confirm',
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

  static String _onstateConfirmActionLabel(String actionType) {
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

  // 调用 28、29 只审阅签入字段。缺币种或费用资料时留空。 / Review only signed fields for calls 28 and 29. Leave unknown currency or fees unset.
  static String _registeredChain(String genesis) {
    final network = _context.registeredNetwork(genesis);
    return network == null
        ? _text("未匹配本地登记：{arg0}", [(genesis).toString()])
        : _text("{arg0}（{arg1}，本地登记）", [
            (network.name).toString(),
            (network.countryCode).toString(),
          ]);
  }

  static String _nationalAmount(BigInt amount, String issuer) {
    final network = _context.registeredNetwork(issuer);
    final decimals = network?.tokenDecimals;
    final symbol = network?.tokenSymbol;
    if (decimals == null ||
        decimals < 0 ||
        decimals > 18 ||
        symbol == null ||
        symbol.isEmpty) {
      return _text("{arg0} 最小单位（精度未确定）", [(amount).toString()]);
    }
    final formatted = _decimalAmount(amount, decimals, group: false);
    return _text("{arg0} {arg1}（{arg2} 最小单位，按本地登记精度{arg3}位）", [
      formatted,
      (symbol).toString(),
      (amount).toString(),
      (decimals).toString(),
    ]);
  }

  static String _nativeAsset(String genesis) {
    final network = _context.registeredNetwork(genesis);
    return network?.tokenSymbol == null
        ? _text("执行链本币（创世哈希：{arg0}）", [(genesis).toString()])
        : _text("{arg0} · {arg1}（本地登记）", [
            (network!.tokenSymbol).toString(),
            (network.countryCode).toString(),
          ]);
  }

  static String _millisecondExpiry(BigInt value) {
    return _localTime(value) ??
        _text("{arg0}（Unix毫秒，超出日期显示范围）", [value.toString()]);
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
      'destination_genesis_hash': ?destination,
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
        if (expiry != null) 'expires_at': expiry.toString(),
      },
      reviewFields: fields,
    );
  }

  static DecodedPayload? _decodeNationalSwap(Uint8List bytes, String action) {
    // Vec 长度用 Compact。Box 不添加 SCALE 标签。 / Use Compact for vector length. Box adds no SCALE tag.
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
    String asset(int? id) {
      if (id != null) return _text("本链外来资产编号{arg0}（币名和精度未确定）", [id.toString()]);
      // 所属链单独展示完整哈希，资产名称无须重复携带链身份。
      return _context.registeredNetwork(context.genesisHash)?.tokenSymbol == null
          ? _text('本链原生资产') : _nativeAsset(context.genesisHash);
    }
    String quantity(BigInt raw, int? id) => id == null
        ? _nationalAmount(raw, context.genesisHash)
        : _text("{arg0} 最小单位（资产编号{arg1}，精度未确定）", [
            (raw).toString(),
            (id).toString(),
          ]);
    final input = action == 'swap_exact_in';
    final fields = <String, String>{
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

  // 逐项解码批量转账，拒绝嵌套、未知调用和损坏载荷。 / Decode each transfer. Reject nesting, unknown calls, and malformed payloads.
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

  // 链上转账 4.0 包含收款账户、小端 u128 金额和有界备注。 / Onchain 4.0 encodes recipient, little-endian u128 amount, and bounded remark.
  // 签名域只在签名时添加。审阅严格消费完整原文，禁止把 32 字节摘要当作授权。
  static DecodedPayload? _mandate(Uint8List bytes, String action) {
    if (bytes.length > 512 || bytes.length < 106) return null;
    final single = action == 'offbank_pay';
    var offset = 0;
    String hash() {
      final value = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
      offset += 32;
      return value;
    }
    String text(int limit, {bool empty = false}) {
      final value = _readStrictBoundedUtf8(bytes, offset, maxLength: limit);
      if (value == null || (!empty && value.$1.isEmpty) || value.$1.codeUnits.any((c) => c>127)) throw const FormatException();
      final n = value.$1.length;
      if (value.$2 - offset != n + (n < 64 ? 1 : 2)) throw const FormatException();
      offset = value.$2;
      return value.$1;
    }
    int time() {
      final value = _readU64Le(bytes, offset);
      offset += 8;
      if (value < 1 || value > 253402300799999) throw const FormatException();
      return value;
    }
    try {
      final genesis = hash();
      final offbank = text(32);
      if (!_validOffbankCid(offbank)) return null;
      final fields = <String,String>{'genesis_hash':genesis,'offbank_cid_number':offbank};
      if (!single) {
        final payer = text(32);
        if (!_isConfigurationPerson(payer)) return null;
        fields['payer_cid'] = payer;
      }
      final wallet = hash();
      fields['payer_account_id'] = wallet;
      fields['citizenpay_expected_signer'] = wallet;
      fields['funding_scope'] = single ? '仅本次付款' : '每次固定金额，可撤销';
      if (single) {
        final target = text(32);
        if (!_validOffbankCid(target)) return null;
        fields['recipient_offbank_cid'] = target;
      } else {
        final subject = bytes[offset++];
        final cid = text(32);
        if (subject > 1 || !_isStructuredInstitutionCid(cid) || (subject == 1) != _isConfigurationPerson(cid)) return null;
        fields['recipient_cid_number'] = cid;
        fields['recipient_kind'] = subject == 1 ? '个人' : '机构';
      }
      final recipient = hash();
      if (!single && recipient == wallet) return null;
      fields['recipient_account_id'] = recipient;
      final amount = _readU128Le(bytes,offset);
      final fee = _readU128Le(bytes,offset+16);
      offset += 32;
      if (amount <= BigInt.zero || (amount + fee).bitLength > 128) return null;
      final gross = amount + fee;
      fields['amount_yuan'] = '${_fenToYuan(amount)} $_unit';
      fields['max_fee_yuan'] = '${_fenToYuan(fee)} $_unit';
      fields['amount_fen'] = amount.toString();
      fields['max_fee_fen'] = fee.toString();
      final id = hash();
      if (id == '0x${'0'*64}') return null;
      fields[single ? 'request_id' : 'authorization_id'] = id;
      if (!single) {
        final immediate = bytes[offset++];
        if (immediate > 1) return null;
        fields['immediate'] = immediate == 1 ? '是' : '否';
      }
      final deadline = time();
      fields['valid_until_ms'] = deadline.toString();
      if (hash() == '0x${'0'*64}') return null;
      if (single) {
        final expires = time();
        if (expires < deadline || expires - deadline > 86400000) return null;
        fields['expires_at_ms'] = expires.toString();
        fields['funding_scope'] = '仅本次付款，最迟结算时间 ${_millisecondExpiry(BigInt.from(expires))}';
      }
      if (!single) {
        final bank = text(32, empty: true);
        if (bank.isNotEmpty && (!_validOffbankCid(bank) || bank == offbank ||
            fields['recipient_kind'] != '个人')) return null;
        final total = _readU128Le(bytes, offset);
        offset += 16;
        final expires = time();
        if (total < gross || expires < deadline) return null;
        fields['recipient_offbank_cid'] = bank;
        fields['total_limit'] = total.toString();
        fields['expires_at_ms'] = expires.toString();
        fields['funding_scope'] = '每次固定金额，可撤销。累计上限（含手续费） ${_fenToYuan(total)} $_unit，有效至 ${_millisecondExpiry(BigInt.from(expires))}';
      }
      if (offset != bytes.length) return null;
      final review = Map<String,String>.of(fields)
        ..removeWhere((key, value) => value.isEmpty || const {
          'citizenpay_expected_signer', 'amount_fen', 'max_fee_fen', 'total_limit', 'expires_at_ms',
        }.contains(key));
      review['valid_until_ms'] = _millisecondExpiry(BigInt.parse(fields['valid_until_ms']!));
      return DecodedPayload(action:action, summary:_text(single?'清算行单次付款':'公民付持续付款授权'), fields:fields, reviewFields:review);
    } on RangeError {return null;} on FormatException {return null;}
  }

  static DecodedPayload? _decodeCitizenPayPayout(
    Uint8List bytes, {
    required bool approval,
  }) {
    var offset = approval ? 0 : 2;
    if (bytes.length < offset + 33) return null;
    final genesis = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    offset += 32;
    if (bytes[offset++] != 1) return null;
    final cid = _readStrictBoundedUtf8(bytes, offset, maxLength: 32);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1)) return null;
    if (!const ['CTZN', 'NATP'].contains(cid.$1.split('-')[1].substring(0, 4))) return null;
    offset = cid.$2;
    if (bytes.length < offset + 136) return null;
    final source = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final recipient = _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64));
    final amount = _readU128Le(bytes, offset + 64);
    final maxFee = _readU128Le(bytes, offset + 80);
    final expires = _readU64Le(bytes, offset + 96);
    final id = _bytesToLowerHex(bytes.sublist(offset + 104, offset + 136));
    if (source == recipient || amount <= BigInt.zero || expires <= 0) return null;
    offset += 136;
    if (approval) {
      if (offset != bytes.length) return null;
    } else {
      final (count, countSize) = _decodeCompactU32(bytes, offset);
      if (countSize == 0 || count != 2) return null;
      offset += countSize;
      final accounts = <String>{};
      for (var i = 0; i < count; i++) {
        if (offset + 32 >= bytes.length) return null;
        final account = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
        if (!accounts.add(account)) return null;
        offset += 32;
        final (length, size) = _decodeCompactU32(bytes, offset);
        if (size == 0 || !const [64, 3309, 5261].contains(length)) return null;
        offset += size + length;
      }
      if (!_hasValidSigningTail(bytes, offset)) return null;
    }
    final fields = {
      'genesis_hash': genesis,
      'source_cid': cid.$1,
      'source_account_id': source,
      'recipient_account_id': recipient,
      'amount_yuan': '${_fenToYuan(amount)} $_unit',
      'max_fee_yuan': '${_fenToYuan(maxFee)} $_unit',
      'authorization_expires_at': expires.toString(),
      'payout_id': id,
    };
    return DecodedPayload(
      action: approval ? 'citizenpay_payout_approval' : 'citizenpay_perout',
      summary: _text(approval ? '公民付出款批准' : '个人公民付出款'),
      fields: fields,
      reviewFields: {
        ...fields,
        'authorization_expires_at': _millisecondExpiry(BigInt.from(expires)),
      },
    );
  }

  // 发起和签署均审阅完整的机构公民付出款条款。
  static DecodedPayload? _decodeCitizenPayOrgout(Uint8List bytes, {required bool signing}) {
    final cid = _readStrictBoundedUtf8(bytes, 2, maxLength: 32);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1) ||
        const ['CTZN', 'NATP'].contains(cid.$1.split('-')[1].substring(0, 4))) {
      return null;
    }
    final role = signing ? null : _readRoleCode(bytes, cid.$2);
    if (!signing && role?.$1 != 'ACCOUNT_ADMINISTRATOR') return null;
    if (signing && bytes.length < cid.$2 + 16) return null;
    final offset = signing ? cid.$2 + 16 : role!.$2;
    if (bytes.length < offset + 104 || !_hasValidSigningTail(bytes, offset + 104)) return null;
    final source = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final recipient = _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64));
    final amount = _readU128Le(bytes, offset + 64);
    final fee = _readU128Le(bytes, offset + 80);
    final expiry = _readU64Le(bytes, offset + 96);
    if (source == recipient || amount <= BigInt.zero || expiry <= 0 || expiry > 253402300799999) return null;
    final fields = {
      'actor_cid_number': cid.$1,
      if (role != null) 'actor_role_code': role.$1,
      if (signing) 'proposal_id': _readU128Le(bytes, cid.$2).toString(),
      'source_account_id': source,
      'recipient_account_id': recipient,
      'amount_yuan': '${_fenToYuan(amount)} $_unit',
      'max_fee_yuan': '${_fenToYuan(fee)} $_unit',
      'authorization_expires_at': expiry.toString(),
    };
    return DecodedPayload(
      action: signing ? 'sign_org_payout' : 'citizenpay_orgout',
      summary: _text(signing ? '签署机构公民付出款' : '发起机构公民付出款'),
      fields: fields,
      reviewFields: {...fields, 'authorization_expires_at': _millisecondExpiry(BigInt.from(expiry))},
    );
  }

  static DecodedPayload? _decodeCitizenPay(Uint8List bytes) {
    if (bytes.length < 124) return null;
    var offset = 2;
    final fields = <String, String>{};
    final payer = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    offset += 32;
    final recipient = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    offset += 32;
    if (payer == recipient) return null;
    fields['payer_account_id'] = payer;
    fields['recipient_account_id'] = recipient;
    final kind = bytes[offset++];
    if (kind > 1) return null;
    final cid = _readStrictBoundedUtf8(bytes, offset, maxLength: 32);
    if (cid == null ||
        !RegExp(r'^[A-Z0-9]+(?:-[A-Z0-9]+){3}$').hasMatch(cid.$1)) {
      return null;
    }
    if (kind == 1 &&
        !RegExp(r'^[A-Z0-9]{5}-(CTZN|NATP)[0-9]-[0-9]{9}-[0-9]{4,10}$')
            .hasMatch(cid.$1)) {
      return null;
    }
    offset = cid.$2;
    if (bytes.length < offset + 16 + 32 + 8 + 1) {
      return null;
    }
    fields['recipient_kind'] = _text(kind == 1 ? '个人' : '机构');
    fields['recipient_cid_number'] = cid.$1;
    final amount = _readU128Le(bytes, offset);
    if (amount <= BigInt.zero) return null;
    offset += 16;
    fields['amount_yuan'] = '${_fenToYuan(amount)} $_unit';
    offset += 32; // 唯一授权号 / Unique authorization ID
    final expires = _readU64Le(bytes, offset);
    if (expires <= 0) return null;
    offset += 8;
    fields['authorization_expires_at'] = expires.toString();
    // 单笔只允许实际付款钱包签署，actor 必须为 None。
    if (bytes[offset++] != 0) return null;
    if (offset >= bytes.length) return null;
    final payerCidTag = bytes[offset++];
    if (payerCidTag > 1) return null;
    if (payerCidTag == 1) {
      final payerCid = _readStrictBoundedUtf8(bytes, offset, maxLength: 32);
      if (payerCid == null ||
          !RegExp(r'^[A-Z0-9]{5}-(CTZN|NATP)[0-9]-[0-9]{9}-[0-9]{4,10}$').hasMatch(payerCid.$1)) {
        return null;
      }
      fields['payer_cid'] = payerCid.$1;
      offset = payerCid.$2;
    }
    if (!_hasValidSigningTail(bytes, offset)) return null;
    return DecodedPayload(
      action: 'citizenpay_once',
      summary: _text('公民付按次付款'),
      fields: {...fields, 'citizenpay_expected_signer': payer},
      reviewFields: fields,
    );
  }

  static DecodedPayload? _decodeTransferWithRemark(Uint8List bytes) {
    // 最短布局为调用头、账户、金额和备注长度。 / Minimum layout: call header, account, amount, and remark length.
    if (bytes.length < 51) {
      return null;
    }

    var offset = 2;

    // 32 字节收款账户。 / 32-byte recipient account.
    final toAccountId = bytes.sublist(offset, offset + 32);
    offset += 32;
    final toAddress = _address(toAccountId.toList());

    // 小端 u128 金额，单位为分。 / Little-endian u128 amount in fen.
    final amountFen = _readU128Le(bytes, offset);
    offset += 16;

    // 备注为有界字节向量。 / The remark is a bounded byte vector.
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

  // 所有签名逐笔审阅相同的来源、收款地址和金额。 / Every signature reviews the same payment terms.
  static DecodedPayload? _decodeInstitutionPayment(Uint8List bytes, String action) {
    final signing = action == 'sign_institution_payment';
    var offset = signing ? 18 : 2;
    if (offset >= bytes.length) return null;
    final kind = bytes[offset++];
    if (kind != 0 && kind != 1 && kind != 4 && kind != 5) return null;
    String? registration;
    if (kind == 5) {
      if (offset + 32 > bytes.length) return null;
      registration = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
      offset += 32;
    }
    BigInt? gross;
    if (kind == 4) {
      if (offset + 16 > bytes.length) return null;
      gross = _readU128Le(bytes, offset);
      offset += 16;
    }
    final cid = _readCidNumber(bytes, offset);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1) || cid.$2 + 80 > bytes.length) return null;
    offset = cid.$2;
    final source = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final recipient = _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64));
    final amount = _readU128Le(bytes, offset + 64);
    if (kind == 5 && source != _offbankAccount(cid.$1,7)) return null;
    if (amount == BigInt.zero || source == recipient) return null;
    offset += 80;
    final (length, size) = _decodeCompactU32(bytes, offset);
    if (size == 0 || length > 256 || offset + size + length > bytes.length ||
        (kind == 4 && length != 0)) {
      return null;
    }
    offset += size;
    final remark = utf8.decode(bytes.sublist(offset, offset + length), allowMalformed: true);
    if (!_hasValidSigningTail(bytes, offset + length)) return null;
    if (gross != null && gross <= amount) return null;
    final type = kind == 5 ? '清算行经营提款' : kind == 0 ? '转账' : kind == 1 ? '专项基金转账' : '转出账户全部余额';
    final amountYuan = _fenToYuan(amount);
    return DecodedPayload(
      action: action,
      summary: '${signing ? '签署' : '发起'}$type $amountYuan $_unit 给 ${_truncateAddress(recipient)}',
      fields: {
        if (signing) 'proposal_id': _readU128Le(bytes, 2).toString(),
        'actor_cid_number': cid.$1,
        'institution_account_id': source,
        'recipient_account_id': recipient,
        'amount_yuan': '$amountYuan $_unit',
        'remark': remark,
        if (registration != null) ...{
          'expected_state_hash':registration,
          'execution_fee_yuan':'${_fenToYuan(_transferFee(amount,length>0))} $_unit',
          'operation_fee_yuan':'${_fenToYuan(_transferFee(BigInt.zero,false))} $_unit',
          'governance_detail':'清算账户支付本金及执行费，签署钱包支付操作费。须保留全部用户负债及100万元。',
        },
        if (gross != null) 'fee_yuan': '${_fenToYuan(gross - amount)} $_unit',
      },
    );
  }

  // 个人多签转账载荷包含资金账户、收款账户、金额和备注。 / Personal payment encodes the funding account, recipient, amount and remark.
  static DecodedPayload? _decodePersonalTransfer(Uint8List bytes) {
    if (bytes.length < 2 + 32 + 32 + 16 + 1) return null;
    var offset = 2;
    if (offset + 32 + 32 + 16 > bytes.length) {
      return null;
    }
    final fundingAccountBytes = bytes.sublist(offset, offset + 32);
    offset += 32;
    final fundingAccount = _bytesToLowerHex(
      Uint8List.fromList(fundingAccountBytes),
    );

    // 直接读取 32 字节收款账户。 / Read the raw 32-byte recipient account.
    final beneficiaryId = bytes.sublist(offset, offset + 32);
    offset += 32;
    final beneficiary = _bytesToLowerHex(Uint8List.fromList(beneficiaryId));

    // 小端 u128 金额。 / Little-endian u128 amount.
    final amountFen = _readU128Le(bytes, offset);
    offset += 16;
    final amountYuan = _fenToYuan(amountFen);

    // 备注字节向量。 / Remark byte vector.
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
      action: 'personal_transfer',
      summary: _text("{arg0}提案转账 {arg1} {arg2} 给 {arg3}", [
        _text("个人多签"),
        (amountYuan).toString(),
        (_unit).toString(),
        (_truncateAddress(beneficiary)).toString(),
      ]),
      fields: <String, String>{
        'personal_account_id': fundingAccount,
        'operation_fee_payer_description': _text("签名管理员钱包"),
        'execution_fee_payer_description': fundingAccount,
        'recipient_account_id': beneficiary,
        'amount_yuan': '$amountYuan $_unit',
        'remark': remark,
        'execution_fee_yuan': '${_fenToYuan(_transferFee(amountFen, remarkLen > 0))} $_unit',
      },
    );
  }

  static DecodedPayload? _decodePersonalOperation(Uint8List bytes) => switch (bytes[1]) {
    0 => _decodeProposeCreatePersonal(bytes),
    1 => _decodeProposeAdminSetChange(bytes),
    2 => _decodePersonalTransfer(bytes),
    3 => _decodeProposeClose(bytes, action: 'propose_close_personal', summaryLabel: _text("个人多签")),
    _ => null,
  };

  // 逐笔签署时，离线钱包同时核验原始个人动作及当前确认的交易尾部。 / Review the original operation and the signing tail for each member transaction.
  static DecodedPayload? _decodePersonalConfirmation(Uint8List bytes, {required bool retry}) {
    if (bytes.length < 20) return null;
    final (length, lengthSize) = _decodeCompactU32(bytes, 18);
    final start = 18 + lengthSize;
    final end = start + length;
    final callEnd = end + (retry ? 0 : 1);
    if (lengthSize == 0 || length == 0 || length > 32768 ||
        !_hasValidSigningTail(bytes, callEnd) ||
        bytes[start] > 3 ||
        (!retry && bytes[end] > 1)) {
      return null;
    }
    final original = _decodePersonalOperation(
      Uint8List.fromList([7, ...bytes.sublist(start, end), ...bytes.sublist(callEnd)]),
    );
    if (original == null) return null;
    final id = _readU128Le(bytes, 2).toString();
    final approve = retry || bytes[end] == 1;
    final fields = {
      'proposal_id': id,
      if (!retry) 'approve': approve.toString(),
      'operation_summary': original.summary,
    };
    return DecodedPayload(
      action: retry ? 'personal_retry' : 'personal_confirm',
      summary: '${retry ? _text("重试") : (approve ? _text("同意") : _text("拒绝"))} · ${original.summary}',
      fields: {...original.fields, ...fields},
      reviewFields: {...original.reviewFields, ...fields},
    );
  }

  static DecodedPayload? _decodePersonalOperationEnd(Uint8List bytes, {required bool cancel}) {
    final original = cancel ? _decodeCancelPassedProposal(bytes) : _decodeFinalizeProposal(bytes);
    if (original == null) return null;
    return DecodedPayload(
      action: cancel ? 'personal_cancel' : 'personal_finalize_expired',
      summary: original.summary,
      fields: original.fields,
      reviewFields: original.reviewFields,
    );
  }

  // 内部表决 20.0 共用提案号、投票凭据和赞成位。 / Internal vote 20.0 shares the proposal ID, voter claim, and approval flag.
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
    } else {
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
        'voter_role_code': voterRoleCode,
        'approve': approve.toString(),
      },
    );
  }

  // 调用 9.3 允许任意账户触发提案终态执行。 / Call 9.3 lets any account trigger proposal finalization.
  static DecodedPayload? _decodeFinalizeProposal(Uint8List bytes) {
    // 调用头和 u128 提案号共 18 字节。 / The call header and u128 proposal ID total 18 bytes.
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

  // 取消提案 9.5 编码 u128 提案号和有界原因。 / Proposal cancellation 9.5 encodes a u128 proposal ID and a bounded reason.
  static DecodedPayload? _decodeCancelPassedProposal(Uint8List bytes) {
    if (bytes.length < 19) {
      return null;
    }
    final proposalId = _readU128Le(bytes, 2);
    var offset = 18;

    // 空原因仍带 Compact(0) 长度。 / An empty reason still encodes a Compact(0) length.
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

  // 联合岗位投票 21.0 读取提案号、CID、岗位和赞成位。 / Joint role vote 21.0 reads proposal ID, CID, role, and approval.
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

  // 公民公投 22.4 读取提案号和赞成位。 / Citizen referendum 22.4 reads proposal ID and approval.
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

  // 普选 22.2 读取提案号及候选人的 CID 和账户。 / Popular vote 22.2 reads proposal ID and the candidate’s CID and account.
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

  // 互选 22.3 另读取投票人岗位码。 / Mutual vote 22.3 also reads the voter’s role code.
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

  /// 读取公民主体的 CID 和账户。 / Read a citizen subject’s CID and account.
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

  // 升级扫码仅提供 32 字节摘要。 / Upgrade scans provide only a 32-byte digest.
  // 岗位授权原文为 GMB 加 0x18、32 字节 CID、机构码、类别、公钥、时间戳和 nonce，共 97 字节。 / Role authorization uses GMB plus 0x18, a 32-byte CID, institution code, kind, key, timestamp, and nonce, totaling 97 bytes.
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

  /// 核对载荷机构码与 CID 内嵌机构码。 / Match the payload’s institution code against the code embedded in the CID.
  static bool _cidContainsInstitutionCode(String cidNumber, String code) {
    final segments = cidNumber.split('-');
    return _isStructuredInstitutionCid(cidNumber) &&
        (code.length == 3 || code.length == 4) &&
        segments.length == 4 &&
        segments[1].startsWith(code);
  }

  /// 离线检查 CID 布局，链上负责完整校验和。 / Check CID layout offline and verify its full checksum on-chain.
  static bool _isStructuredInstitutionCid(String cidNumber) {
    if (!RegExp(
      r'^[A-Z0-9]{5}-[A-Z0-9]{5}-[0-9]{9}-[0-9]{4,10}$',
    ).hasMatch(cidNumber)) {
      return false;
    }
    final text = cidNumber.split('-').last;
    final year = int.tryParse(text);
    // 年份为 u32，至少四位，拒绝多余前导零。 / Years are u32 with at least four digits and no extra leading zeros.
    return year != null &&
        year <= 0xffffffff &&
        year.toString().padLeft(4, '0') == text;
  }

  /// 读取右补零的 32 字节 CID。 / Read a zero-padded 32-byte CID.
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

  // 调用 30.6 或 31.6 读取机构 CID、六字段名称、操作人 CID 和岗位码。 / Call 30.6 or 31.6 reads institution CID, six name fields, actor CID, and role code.
  static DecodedPayload? _decodeInstitutionRegistration(
    Uint8List bytes,
    String action, {required bool isPublic}
  ) {
    final cid = _readCidNumber(bytes, 2);
    if (cid == null) return null;
    var offset = cid.$2;
    final fields = <String, String>{'cid_number': cid.$1};
    for (final key in [
      'full_name', 'short_name', 'full_name_zh', 'short_name_zh',
      'full_name_en', 'short_name_en',
    ]) {
      final value = _readInstitutionName(bytes, offset);
      if (value == null || value.$1.trim().isEmpty) return null;
      fields[key] = value.$1;
      offset = value.$2;
    }
    final town = _readBoundedUtf8(bytes, offset);
    if (town == null || town.$2 >= bytes.length) return null;
    fields['town_code'] = town.$1;
    offset = town.$2;
    final parentTag = bytes[offset++];
    if (parentTag == 1) {
      final parent = _readCidNumber(bytes, offset);
      if (parent == null) return null;
      fields['parent_cid_number'] = parent.$1;
      offset = parent.$2;
    } else if (parentTag != 0) {
      return null;
    }
    final nameEnd = _readRegistrationRepresentativeName(bytes, offset, fields, allowEmpty: !isPublic);
    if (nameEnd == null) return null;
    offset = nameEnd;
    final representative = _readCidNumber(bytes, offset);
    if (representative == null) return null;
    fields['representative_person_cid'] = representative.$1;
    offset = representative.$2;
    final details = <String>[];
    for (final label in ['系统管理员', '账户管理员']) {
      final (count, size) = _decodeCompactU32(bytes, offset);
      if (size == 0 || count > (label == '账户管理员' ? 99 : 20) || (label == '账户管理员' && count < 3)) return null;
      offset += size;
      final people = <String>{};
      for (var i = 0; i < count; i++) {
        final person = _readCidNumber(bytes, offset);
        if (person == null || !_isConfigurationPerson(person.$1) || !people.add(person.$1)) return null;
        offset = person.$2;
      }
      details.add('$label：${people.isEmpty ? '空缺' : people.join('、')}');
    }
    final roles = _readRoleMutations(bytes, offset, isPublic: isPublic, details: details, creationOnly: true);
    if (roles == null) return null;
    fields['governance_detail'] = details.join('；');
    offset = roles.$2;
    // SCALE Option<RegistrationPayment>: payer, recipient, expiry, detached proof.
    if (offset >= bytes.length || bytes[offset++] != 1 || offset + 72 > bytes.length) return null;
    fields['payer_account_id'] = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    fields['recipient_account_id'] = _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64));
    final expiry = _readU64Le(bytes, offset + 64);
    if (expiry <= 0) return null;
    final proofEnd = _readProofs(bytes, offset + 72, 1);
    if (proofEnd == null) return null;
    offset = proofEnd;
    final trade = _readRegistrationTradeName(bytes, offset, fields, expected: !isPublic);
    if (trade == null) return null;
    offset = trade;
    _setRegistrationFees(fields, private: !isPublic);
    final actor = _readCidNumber(bytes, offset);
    if (actor == null) return null;
    final role = _readRoleCode(bytes, actor.$2);
    if (role == null || !_hasValidSigningTail(bytes, role.$2)) return null;
    fields['actor_cid_number'] = actor.$1;
    fields['actor_role_code'] = role.$1;
    fields['fee_payer_description'] = _text("法定代表人钱包");
    return DecodedPayload(action: action, summary: fields['full_name']!, fields: fields);
  }

  static int? _readRegistrationTradeName(
    Uint8List bytes, int offset, Map<String, String> fields,
    {required bool expected, bool allowProof = true}
  ) {
    if (offset >= bytes.length) return null;
    final present = bytes[offset++];
    if (!expected) return present == 0 ? offset : null;
    if (present != 1 || offset >= bytes.length || bytes[offset++] > 6) return null;
    final name = _readStrictBoundedUtf8(bytes, offset, maxLength: 96);
    if (name == null || name.$1.isEmpty || name.$2 >= bytes.length) return null;
    fields['trade_name'] = name.$1;
    offset = name.$2;
    final proof = bytes[offset++];
    if (proof == 0) {
      fields['trade_name_mode'] = _text("非注册商号");
      return offset;
    }
    if (proof != 1 || !allowProof) return null;
    final root = _readStrictBoundedUtf8(bytes, offset, maxLength: 96);
    if (root == null || root.$1.isEmpty || root.$2 + 96 > bytes.length) return null;
    fields['trade_name_mode'] = _text("注册商号");
    fields['protected_trade_name'] = root.$1;
    return root.$2 + 96;
  }

  static void _setRegistrationFees(Map<String, String> fields, {required bool private}) {
    fields['registration_principal_yuan'] = private ? '100.00' : '10000.00';
    fields['registration_fee_yuan'] = private ? '0.10' : '10.00';
    fields['registration_total_yuan'] = private ? '100.10' : '10010.00';
  }

  static String _registrationKind(String cid) {
    final part = cid.split('-')[1];
    final code = part.substring(0, 4);
    return InstitutionCode.isPrivateLegal(code) || InstitutionCode.isUnincorporated(code)
        ? code : part.substring(0, 3);
  }

  // 自主登记交易和管理员签名共用机构、属地和法定代表人的审阅字段。
  static (Map<String, String>, int)? _readSelfRegistration(Uint8List bytes, int start) {
    final cid = _readCidNumber(bytes, start);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1)) return null;
    final kind = _registrationKind(cid.$1);
    if (const {'SFGF', 'UNIN', 'SUN', 'JUN', 'SFSC', 'JSCH'}.contains(kind) ||
        (!InstitutionCode.isPrivateLegal(kind) && !InstitutionCode.isUnincorporated(kind))) return null;
    var offset = cid.$2;
    final fields = <String, String>{'cid_number': cid.$1, 'institution_code': kind, 'registry_scope': cid.$1.split('-').first};
    for (final key in ['full_name', 'short_name', 'full_name_zh', 'short_name_zh', 'full_name_en', 'short_name_en']) {
      final value = _readInstitutionName(bytes, offset);
      if (value == null) return null;
      fields[key] = value.$1;
      offset = value.$2;
    }
    if (offset >= bytes.length || bytes[offset++] != 0) return null;
    final nameEnd = _readRegistrationRepresentativeName(bytes, offset, fields, allowEmpty: true);
    if (nameEnd == null) return null;
    offset = nameEnd;
    final representative = _readCidNumber(bytes, offset);
    if (representative == null || !_isConfigurationPerson(representative.$1)) return null;
    fields['representative_person_cid'] = representative.$1;
    offset = representative.$2;
    return (fields, offset);
  }

  static const _minimumRegistrationAdministrators = 2;

  static DecodedPayload? _decodeSelfRegistrationApproval(Uint8List bytes) {
    final registration = _readSelfRegistration(bytes, 32);
    if (registration == null || registration.$2 + 40 > bytes.length) return null;
    final (fields, start) = registration;
    final expiry = _readU64Le(bytes, start + 32);
    final (count, size) = _decodeCompactU32(bytes, start + 40);
    if (size == 0 || count < _minimumRegistrationAdministrators || count > 20) return null;
    var offset = start + 40 + size;
    final people = <String, String>{};
    for (var i = 0; i < count; i++) {
      final person = _readCidNumber(bytes, offset);
      if (person == null || !_isConfigurationPerson(person.$1) || people.containsKey(person.$1) ||
          person.$2 + 32 > bytes.length) return null;
      people[person.$1] = _bytesToLowerHex(bytes.sublist(person.$2, person.$2 + 32));
      offset = person.$2 + 32;
    }
    final trade = _readRegistrationTradeName(bytes, offset, fields, expected: true, allowProof: false);
    if (trade == null) return null;
    offset = trade;
    if (offset + 4 != bytes.length) return null;
    final index = ByteData.sublistView(bytes).getUint32(offset, Endian.little);
    if (index >= people.length) return null;
    final person = people.entries.elementAt(index);
    return DecodedPayload(action: 'self_registration_approval', summary: fields['full_name']!, fields: {
      ...fields,
      'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
      'signing_person_cid': person.key,
      'actor_role_code': 'SYSTEM_ADINISTRATOR',
      'account_id': person.value,
      'authorization_expires_at': expiry.toString(),
      'governance_detail': '系统管理员：${people.keys.join('、')}',
    });
  }

  static DecodedPayload? _decodeSelfRegistration(Uint8List bytes) {
    final registration = _readSelfRegistration(bytes, 2);
    if (registration == null || registration.$2 + 8 > bytes.length) return null;
    final (fields, start) = registration;
    final (count, size) = _decodeCompactU32(bytes, start + 8);
    if (size == 0 || count < _minimumRegistrationAdministrators || count > 20) return null;
    var offset = start + 8 + size;
    final people = <String>{};
    for (var i = 0; i < count; i++) {
      final person = _readCidNumber(bytes, offset);
      if (person == null || !_isConfigurationPerson(person.$1) || !people.add(person.$1) ||
          person.$2 + 32 > bytes.length) return null;
      final end = _readProofs(bytes, person.$2 + 32, 1);
      if (end == null) return null;
      offset = end;
    }
    if (offset + 32 > bytes.length) return null;
    fields['recipient_account_id'] = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    offset += 32;
    fields['fee_payer_description'] = _text("法定代表人钱包");
    final trade = _readRegistrationTradeName(bytes, offset, fields, expected: true, allowProof: false);
    if (trade == null) return null;
    offset = trade;
    _setRegistrationFees(fields, private: true);
    if (!_hasValidSigningTail(bytes, offset)) return null;
    fields['authorization_expires_at'] = _readU64Le(bytes, start).toString();
    fields['governance_detail'] = '系统管理员：${people.join('、')}';
    return DecodedPayload(action: 'self_registration', summary: fields['full_name']!, fields: fields);
  }

  /// 资料确认和链交易共用字段解码，审核内容直接取自待签字节。
  static DecodedPayload? _decodeRegistrationChange(Uint8List bytes,
      {required bool institution, required bool approval}) {
    var offset = 2;
    final fields = <String, String>{};
    if (approval) {
      final domain = ascii.encode(institution ? 'PRIVATE_REGISTRATION_V1' : 'CID_RESIDENCE_V1');
      if (!_hasPrefix(bytes, domain) || domain.length + 32 > bytes.length) return null;
      offset = domain.length + 32;
      fields['genesis_hash'] = _bytesToLowerHex(bytes.sublist(domain.length, offset));
    }
    String? readCid() {
      final read = _readCidNumber(bytes, offset);
      if (read == null) return null;
      offset = read.$2;
      return read.$1;
    }

    String? cid = institution ? readCid() : null;
    final source = readCid();
    if (source == null) return null;
    fields['actor_cid_number'] = source;
    if (!approval) {
      final role = _readRoleCode(bytes, offset);
      if (role == null) return null;
      fields['actor_role_code'] = role.$1;
      offset = role.$2;
    }
    if (!institution) {
      cid = readCid();
      if (offset + 32 > bytes.length) return null;
      fields['account_id'] = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
      offset += 32;
    }
    final target = readCid();
    if (cid == null || target == null || offset + 5 >= bytes.length) return null;
    fields['cid_number'] = cid;
    fields['target_registry_cid'] = target;
    final area = String.fromCharCodes(bytes.sublist(offset, offset + 5));
    if (!RegExp(r'^[A-Z]{2}[0-9]{3}$').hasMatch(area)) return null;
    offset += 5;
    if (institution) {
      fields['registration_area'] = area;
      final names = bytes[offset++];
      if (names > 1) return null;
      if (names == 1) {
        for (final key in const ['full_name', 'short_name', 'full_name_zh',
          'short_name_zh', 'full_name_en', 'short_name_en']) {
          final name = _readInstitutionName(bytes, offset);
          if (name == null || name.$1.isEmpty) return null;
          fields[key] = name.$1;
          offset = name.$2;
        }
      }
      if (offset >= bytes.length) return null;
      final trade = _readRegistrationTradeName(bytes, offset, fields, expected: bytes[offset] == 1);
      if (trade == null || trade + 64 > bytes.length) return null;
      fields['account_id'] = _bytesToLowerHex(bytes.sublist(trade, trade + 32));
      final signerRole = _readRoleCode(bytes, trade + 64);
      if (signerRole == null || !['LR', 'SYSTEM_ADINISTRATOR'].contains(signerRole.$1)) return null;
      fields['signer_role'] = signerRole.$1;
      offset = signerRole.$2;
    } else {
      final present = bytes[offset++];
      if (present > 1 || offset + 3 * present > bytes.length) return null;
      final town = present == 1 ? String.fromCharCodes(bytes.sublist(offset, offset + 3)) : '';
      if (present == 1 && !RegExp(r'^[0-9]{3}$').hasMatch(town)) return null;
      fields['residence'] = town.isEmpty ? area : '$area / $town';
      offset += 3 * present;
    }
    if (offset + 40 > bytes.length) return null;
    fields['expected_state_hash'] = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final expires = _readU64Le(bytes, offset + 32);
    fields['authorization_expires_at'] = expires.toString();
    offset += 40;
    if (approval) {
      if (offset != bytes.length) return null;
    } else {
      final (len, size) = _decodeCompactU32(bytes, offset);
      if (size == 0 || ![64, 5261].contains(len) ||
          !_hasValidSigningTail(bytes, offset + size + len)) return null;
    }
    return DecodedPayload(
      action: institution
          ? (approval ? 'registration_approval' : 'update_private_institution_info')
          : (approval ? 'residence_approval' : 'change_residence'),
      summary: institution ? '修改机构资料 $cid' : '变更居住地 $cid',
      fields: fields,
      reviewFields: {...fields, 'authorization_expires_at': _formatUnixSeconds(expires)},
    );
  }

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

  // 开户联署绑定机构 CID、请求编号和账户名称。
  static (BigInt?, int)? _readAccountOperationId(Uint8List bytes, int offset) {
    if (offset >= bytes.length) return null;
    final tag = bytes[offset++];
    if (tag == 0) return (null, offset);
    if (tag != 1 || offset + 16 > bytes.length) return null;
    return (_readU128Le(bytes, offset), offset + 16);
  }

  static DecodedPayload? _decodeAddInstitutionAccount(
    Uint8List bytes, {required String action, required String entityLabel}
  ) {
    final cid = _readCidNumber(bytes, 2);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1)) return null;
    final request = _readAccountOperationId(bytes, cid.$2);
    if (request == null) return null;
    final (count, size) = _decodeCompactU32(bytes, request.$2);
    if (size == 0 || count == 0 || count > 16) return null;
    var offset = request.$2 + size;
    final names = <String>[];
    for (var index = 0; index < count; index++) {
      final name = _readStrictBoundedUtf8(bytes, offset, maxLength: 128);
      if (name == null || name.$1.trim().isEmpty || names.contains(name.$1)) return null;
      names.add(name.$1);
      offset = name.$2;
    }
    if (!_hasValidSigningTail(bytes, offset)) return null;
    return DecodedPayload(action: action,
      summary: '${request.$1 == null ? '发起' : '签署'}$entityLabel开户',
      fields: {
        'cid_number': cid.$1, 'account_names': names.join('、'),
        'account_count': count.toString(), 'actor_cid_number': cid.$1,
        if (request.$1 != null) 'proposal_id': request.$1.toString(),
      });
  }

  // 公权或私权机构治理提案。 / Public or private institution governance proposal.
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
    final detail = <String>[];
    if (cid.$2 >= bytes.length || bytes[cid.$2] != 0) return null;
    final changes = _readAssignmentChanges(bytes, cid.$2 + 1, isPublic: isPublic, details: detail,
      blockedRoles: isPublic && const {'NRC', 'PRC', 'PRB'}.any((code) => RegExp('-$code[A-Z0-9]{2}-').hasMatch(cid.$1))
          ? const {'COMMITTEE_MEMBER', 'DIRECTOR'} : const {});
    if (changes == null || changes.$1 == 0 || changes.$2 >= bytes.length || bytes[changes.$2] != 0) return null;
    final governance = (detail.join('；'), changes.$2 + 1);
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

  // SCALE 任免请求，审阅员必须看到所有目标人员和权限。 / Decode every target person and permission of the appointment.
  static DecodedPayload? _decodeInstitutionAppointment(
    Uint8List bytes, {required bool approval, bool isPublic = false, bool federal = false, bool municipal = false}
  ) {
    var offset = approval ? 32 : 2;
    String? actorCid;
    String? actorRole;
    if (approval && municipal) {
      final actor = _readCidNumber(bytes, offset);
      if (actor == null || !_isStructuredInstitutionCid(actor.$1) ||
          !RegExp(r'-CREG[A-Z0-9]-').hasMatch(actor.$1)) {
        return null;
      }
      actorCid = actor.$1;
      offset = actor.$2;
    }
    final cid = _readCidNumber(bytes, offset);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1)) return null;
    offset = cid.$2;
    if (!approval) {
      final actor = _readCidNumber(bytes, offset);
      if (actor == null || !_isStructuredInstitutionCid(actor.$1)) return null;
      actorCid = actor.$1;
      federal = actorCid == 'ZS001-FRG07-249474503-2026' && actorCid != cid.$1;
      municipal = actorCid != cid.$1 && RegExp(r'-CREG[A-Z0-9]-').hasMatch(actorCid);
      final role = _readRoleCode(bytes, actor.$2);
      if (role == null) return null;
      actorRole = role.$1;
      offset = role.$2;
    }
    if (offset >= bytes.length) return null;
    final kind = bytes[offset++];
    if (kind == 2 || kind == 3 || kind == 4) return null;
    if (!approval && !isPublic && kind > 1 && kind != 7) return null;
    if (municipal && (actorCid == null || actorCid == cid.$1 ||
        actorCid.split('-').first != cid.$1.split('-').first ||
        RegExp(r'-CREG[A-Z0-9]-').hasMatch(cid.$1))) {
      return null;
    }
    final commissioner = municipal ? 'CITY_REGISTRY_COMMISSIONER'
        : federal ? 'FEDERAL_REGISTRY_COMMISSIONER' : null;
    if (commissioner != null && kind != 0 && kind != 1 && kind != 7) return null;
    if (kind == 7 && commissioner == null) return null;
    if (kind == 8 && (federal || municipal || (!approval && actorCid != cid.$1))) return null;
    if (!approval && commissioner != null && actorRole != commissioner) return null;
    bool eligible(String role) => commissioner != null
        ? role == commissioner || role == 'SYSTEM_ADINISTRATOR'
        : _isConfigurationRole(role) || (kind != 8 && role == 'PRESIDENT');
    if (kind == 8 && !approval && !_isConfigurationRole(actorRole!)) return null;
    final details = <String>[];
    if (kind == 0) {
      if (offset >= bytes.length) return null;
      final change = bytes[offset++];
      if (change == 0) {
        final family = _readBoundedUtf8(bytes, offset);
        if (family == null) return null;
        final given = _readBoundedUtf8(bytes, family.$2);
        if (given == null) return null;
        final person = _readCidNumber(bytes, given.$2);
        if (person == null || !_isConfigurationPerson(person.$1)) return null;
        details.add('任命法定代表人 ${family.$1}${given.$1} · ${person.$1}');
        offset = person.$2;
      } else if (change == 1) {
        details.add('解除法定代表人任职');
      } else {
        return null;
      }
    } else if (kind == 1) {
      for (final label in ['解除系统管理员', '任命系统管理员']) {
        if (offset >= bytes.length) return null;
        final option = bytes[offset++];
        if (option == 0) continue;
        if (option != 1) return null;
        final person = _readCidNumber(bytes, offset);
        if (person == null || !_isConfigurationPerson(person.$1)) return null;
        details.add('$label ${person.$1}');
        offset = person.$2;
      }
    } else if (kind == 5) {
      final office = _readRoleCode(bytes, offset);
      if (office == null) return null;
      final previous = _readOptionalCidNumber(bytes, office.$2);
      if (previous == null ||
          (previous.$1 != null && !_isConfigurationPerson(previous.$1!))) {
        return null;
      }
      offset = previous.$2;
      if (offset >= bytes.length) return null;
      final member = bytes[offset++];
      if (member > 1 || (member == 0 && previous.$1 == null)) return null;
      details.add('目标职务 ${office.$1}');
      if (previous.$1 != null) details.add('解除任职 ${previous.$1}');
      if (member == 1) {
        final person = _readCidNumber(bytes, offset);
        if (person == null || !_isConfigurationPerson(person.$1) || person.$2 + 8 > bytes.length) return null;
        details.add('拟任人员 ${person.$1} · 任期 ${_readU32Le(bytes, person.$2)}–${_readU32Le(bytes, person.$2 + 4)}');
        offset = person.$2 + 8;
      }
      if (offset >= bytes.length || bytes[offset] > 1) return null;
      details.insert(0, bytes[offset++] == 0 ? '政府职务提名' : '政府职务任免');
    } else if (kind == 6) {
      final person = _readCidNumber(bytes, offset);
      if (person == null || !_isConfigurationPerson(person.$1) || person.$2 >= bytes.length) return null;
      offset = person.$2;
      final hasProvince = bytes[offset++];
      if (hasProvince > 1 || offset + (hasProvince == 1 ? 3 : 1) > bytes.length) return null;
      var area = '境内';
      if (hasProvince == 1) {
        final first = bytes[offset++];
        final second = bytes[offset++];
        if (first < 65 || first > 90 || second < 65 || second > 90) return null;
        area = String.fromCharCodes([first, second]);
      }
      final years = bytes[offset++];
      if (years > 125) return null;
      details.add(years == 0 ? '撤回居住年限核验 ${person.$1} · $area'
          : '核验居住年限 ${person.$1} · $area · $years 年');
    } else if (kind == 7) {
      final entries = _readAssignmentTargets(bytes, offset, isPublic: isPublic, details: details, termRequired: false);
      if (entries == null || entries.$1 < 3) return null;
      details.insert(0, '账户管理员调整为以下人员');
      offset = entries.$2;
    } else if (kind == 8) {
      final code = cid.$1.split('-')[1].substring(0, 3);
      if (code != 'NRC' && code != 'PRC' && code != 'PRB') return null;
      final (count, size) = _decodeCompactU32(bytes, offset);
      if (size == 0 || count < (code == 'NRC' ? 15 : 7) ||
          count > (code == 'NRC' ? 19 : 9)) {
        return null;
      }
      offset += size;
      final people = <String>{};
      for (var i = 0; i < count; i++) {
        final person = _readCidNumber(bytes, offset);
        if (person == null || !_isConfigurationPerson(person.$1) ||
            !person.$1.split('-')[1].startsWith('CTZN') || !people.add(person.$1)) {
          return null;
        }
        offset = person.$2;
      }
      details.add('${code == 'PRB' ? '董事' : '委员'}完整目标名册（$count 人）：${people.join('、')}');
    } else {
      return null;
    }
    if (details.isEmpty || offset + 40 > bytes.length) return null;
    final state = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final expires = _readU64Le(bytes, offset + 32);
    if (expires <= 0 || expires > 253402300799) return null;
    offset += 40;
    String? person;
    if (approval) {
      final role = _readRoleCode(bytes, offset);
      if (role == null || !eligible(role.$1)) return null;
      final signer = _readCidNumber(bytes, role.$2);
      if (signer == null || !_isConfigurationPerson(signer.$1) || signer.$2 != bytes.length) return null;
      actorRole = role.$1;
      person = signer.$1;
    } else {
      {
        final (count, size) = _decodeCompactU32(bytes, offset);
        if (size == 0 || count > 1990) return null;
        offset += size;
        final roles = <String>{};
        final accounts = <String>{};
        var commissioners = 0;
        var admins = 0;
        for (var i = 0; i < count; i++) {
          final role = _readRoleCode(bytes, offset);
          if (role == null || !eligible(role.$1) ||
              role.$2 + 32 > bytes.length) {
            return null;
          }
          final account = _bytesToLowerHex(bytes.sublist(role.$2, role.$2 + 32));
          if (!roles.add('${role.$1}:$account')) return null;
          if (commissioner != null && !accounts.add(account)) return null;
          final (length, lengthSize) = _decodeCompactU32(bytes, role.$2 + 32);
          if (lengthSize == 0 || !const [64, 3309, 5261].contains(length)) return null;
          offset = role.$2 + 32 + lengthSize + length;
          if (role.$1 == commissioner) commissioners++;
          if (role.$1 == 'SYSTEM_ADINISTRATOR') admins++;
        }
        if (commissioner != null && !((commissioners == 1 && admins == 1) ||
            (commissioners == 3 && admins == 0))) {
          return null;
        }
      }
      if (!_hasValidSigningTail(bytes, offset)) return null;
    }
    final fields = <String, String>{
      'cid_number': cid.$1,
      'actor_role_code': actorRole!,
      'governance_detail': details.join('；'),
      'expected_state_hash': state,
      'authorization_expires_at': expires.toString(),
      'actor_cid_number': ?actorCid,
      'signing_person_cid': ?person,
      if (approval) 'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
    };
    return DecodedPayload(
      action: approval ? (municipal ? 'city_registry_appointment_approval'
          : federal ? 'federal_registry_appointment_approval' : 'institution_appointment_approval') :
          (isPublic ? 'appoint_public_institution' : 'appoint_private_institution'),
      summary: _text(approval ? '签署机构任免' : '提交机构任免'),
      fields: fields,
      reviewFields: {...fields, 'authorization_expires_at': _formatUnixSeconds(expires)},
    );
  }

  static DecodedPayload? _decodeLocalRoleApproval(Uint8List bytes) {
    final cid = _readCidNumber(bytes, 32);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1)) return null;
    final detail = _readStrictBoundedUtf8(bytes, cid.$2, maxLength: 16384);
    if (detail == null || detail.$2 + 8 > bytes.length) return null;
    final expires = _readU64Le(bytes, detail.$2);
    if (expires <= 0 || expires > 253402300799) return null;
    final role = _readRoleCode(bytes, detail.$2 + 8);
    if (role == null || !_isConfigurationRole(role.$1)) return null;
    final person = _readCidNumber(bytes, role.$2);
    if (person == null || !_isConfigurationPerson(person.$1) || person.$2 != bytes.length) return null;
    final fields = {
      'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
      'cid_number': cid.$1,
      'actor_role_code': role.$1,
      'signing_person_cid': person.$1,
      'governance_detail': detail.$1,
      'authorization_expires_at': expires.toString(),
    };
    return DecodedPayload(action: 'local_role_approval', summary: _text('签署本节点岗位配置'),
        fields: fields, reviewFields: {...fields, 'authorization_expires_at': _formatUnixSeconds(expires)});
  }

  static DecodedPayload? _decodeInstitutionConfiguration(
    Uint8List bytes, {
    required bool approval,
    bool isPublic = false,
    bool presidential = false,
  }) {
    final cid = _readCidNumber(bytes, approval ? 32 : 2);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1)) return null;
    var offset = cid.$2;
    String? role;
    if (!approval) {
      final actor = _readRoleCode(bytes, offset);
      if (actor == null) return null;
      role = actor.$1;
      offset = actor.$2;
    }
    bool allowedRole(String role) =>
        presidential ? role == 'LR' || role == 'PRESIDENT' : _isConfigurationRole(role);
    final details = <String>[];
    final mutations = _readRoleMutations(bytes, offset, isPublic: isPublic, details: details, presidential: presidential);
    if (mutations == null) return null;
    final assignments = _readAssignmentChanges(bytes, mutations.$2, isPublic: isPublic, details: details);
    if (assignments == null || assignments.$2 >= bytes.length || (presidential && assignments.$1 != 0)) return null;
    offset = assignments.$2;
    final policy = bytes[offset++];
    if (policy > 1) return null;
    if (policy == 1) {
      final (count, size) = _decodeCompactU32(bytes, offset);
      if (size == 0 || count > 64) return null;
      offset += size;
      final changed = <String>{};
      for (var i = 0; i < count; i++) {
        final changedRole = _readRoleCode(bytes, offset);
        if (changedRole == null || !changedRole.$1.startsWith('R_') ||
            !changed.add(changedRole.$1)) {
          return null;
        }
        details.add('替换岗位 ${changedRole.$1} 的权限');
        final permissions = _skipRolePermissionSpecs(bytes, changedRole.$2, details: details);
        if (permissions == null || permissions.$1 == 0) return null;
        offset = permissions.$2;
      }
      if (offset >= bytes.length) return null;
      final threshold = bytes[offset++];
      if (threshold == 1) {
        if (presidential || offset + 4 > bytes.length) return null;
        details.add('治理阈值改为 ${_readU32Le(bytes, offset)}');
        offset += 4;
      } else if (threshold != 0 || count == 0) {
        return null;
      }
    }
    if (offset >= bytes.length) return null;
    if (details.isEmpty || offset + 40 > bytes.length) return null;
    final expected = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final expires = _readU64Le(bytes, offset + 32);
    if (expires <= 0 || expires > 253402300799) return null;
    offset += 40;
    String? person;
    if (approval) {
      final actor = _readRoleCode(bytes, offset);
      if (actor == null) return null;
      role = actor.$1;
      final target = _readCidNumber(bytes, actor.$2);
      if (target == null || target.$2 != bytes.length ||
          !_isConfigurationPerson(target.$1)) {
        return null;
      }
      person = target.$1;
    } else {
      final (count, size) = _decodeCompactU32(bytes, offset);
      if (size == 0 || count > 1989 || (presidential && count != 2)) return null;
      offset += size;
      final proofs = <String>{};
      final roles = <String>{};
      for (var i = 0; i < count; i++) {
        final signerRole = _readRoleCode(bytes, offset);
        if (signerRole == null || !allowedRole(signerRole.$1) ||
            signerRole.$2 + 32 > bytes.length) {
          return null;
        }
        final end = signerRole.$2 + 32;
        final signer = _bytesToLowerHex(bytes.sublist(signerRole.$2, end));
        if (!proofs.add('${signerRole.$1}:$signer')) return null;
        if (presidential && !roles.add(signerRole.$1)) return null;
        final (length, lengthSize) = _decodeCompactU32(bytes, end);
        if (lengthSize == 0 || !const [64, 3309, 5261].contains(length)) return null;
        offset = end + lengthSize + length;
      }
      if (!_hasValidSigningTail(bytes, offset)) return null;
    }
    if (!allowedRole(role!)) return null;
    final fields = {
      'cid_number': cid.$1,
      'governance_detail': details.join('；'),
      'actor_role_code': role,
      'expected_state_hash': expected,
      'authorization_expires_at': expires.toString(),
      'signing_person_cid': ?person,
      if (approval) 'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
      if (!approval) 'fee_payer_description': presidential
          ? _text('提交签名钱包')
          : _reviewValue('fee_payer_description', {'actor_cid_number': cid.$1}),
    };
    return DecodedPayload(
      action: presidential
          ? (approval ? 'presidential_configuration_approval' : 'configure_presidential_institution')
          : (approval ? 'institution_configuration_approval' :
              (isPublic ? 'configure_public_institution' : 'configure_private_institution')),
      summary: _text(presidential
          ? (approval ? '签署总统府对外岗位配置' : '提交总统府对外岗位配置')
          : (approval ? '签署机构配置' : '提交机构配置')),
      fields: fields,
      reviewFields: {...fields, 'authorization_expires_at': _formatUnixSeconds(expires)},
    );
  }

  static bool _isConfigurationPerson(String cid) {
    if (!_isStructuredInstitutionCid(cid)) return false;
    return const ['CTZN', 'NATP'].contains(cid.split('-')[1].substring(0, 4));
  }

  static bool _isConfigurationRole(String role) =>
      role == 'LR' || role == 'SYSTEM_ADINISTRATOR';


  static DecodedPayload? _decodeProposeResolutionIssuance(Uint8List bytes) {
    if (bytes.length < 3) {
      return null;
    }
    var offset =
        2; // 跳过调用头 / Skip the call header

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

    // 发行理由为字节向量。 / The reason is a byte vector.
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

    // 总额为小端 u128。 / Total amount is little-endian u128.
    if (offset + 16 > bytes.length) {
      return null;
    }
    final totalAmountFen = _readU128Le(bytes, offset);
    offset += 16;

    // 每个分配项有 32 字节账户和 16 字节金额。 / Each allocation has a 32-byte account and 16-byte amount.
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

  // 个人多签创建 7.0 读取名称、管理员、普通阈值和金额。 / Personal multisig creation 7.0 reads name, admins, threshold, and amount.
  static DecodedPayload? _decodeProposeCreatePersonal(Uint8List bytes) {
    if (bytes.length < 2 + 1 + 1 + 32 * 2 + 16) {
      return null;
    }
    var offset = 2;

    // 账户名为有界字节向量。 / The account name is a bounded byte vector.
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

    // 金额为 u128。 / The amount is u128.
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

  /// 注销联署绑定机构 CID、请求编号和自定义账户地址。
  static DecodedPayload? _decodeProposeCloseInstitution(
    Uint8List bytes, {required String action, required String entityLabel}
  ) {
    final cid = _readCidNumber(bytes, 2);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1)) return null;
    final request = _readAccountOperationId(bytes, cid.$2);
    if (request == null || bytes.length < request.$2 + 32 ||
        !_hasValidSigningTail(bytes, request.$2 + 32)) {
      return null;
    }
    final account = _bytesToLowerHex(bytes.sublist(request.$2, request.$2 + 32));
    return DecodedPayload(action: action,
      summary: '${request.$1 == null ? '发起' : '签署'}$entityLabel账户注销',
      fields: {'actor_cid_number': cid.$1, 'institution_account_id': account,
        if (request.$1 != null) 'proposal_id': request.$1.toString()});
  }

  static DecodedPayload? _decodeProposeClose(
    Uint8List bytes, {
    required String action,
    required String summaryLabel,
  }) {
    // 调用头和两个账户共 66 字节。 / Header and two accounts total 66 bytes.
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
      fields: {'account_id': multisig, 'recipient_account_id': beneficiary},
    );
  }

  // 销毁 13.0 读取操作人、岗位、机构账户及金额。 / Destruction 13.0 reads actor, role, institution account, and amount.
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

  // 调用 7.1 只变更个人多签成员，读取账户、成员名单及新阈值。 / Call 7.1 changes personal multisig members and reads the account, roster, and new threshold.
  static DecodedPayload? _decodeProposeAdminSetChange(Uint8List bytes) {
    if (bytes.length < 2 + 32 + 1 + 4) return null;
    var offset = 2;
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
    if (!(newThreshold >= 1 && newThreshold <= adminsLen)) {
      return null;
    }
    final thresholdLabel = '$newThreshold/$adminsLen';
    const action = 'propose_personal_admin_set_change';

    return DecodedPayload(
      action: action,
      summary: _text("个人多签管理员集合变更：{arg0} → {arg1} 人，阈值 {arg2}", [
        (_bytesToCc58(accountBytes)).toString(),
        (adminsLen).toString(),
        (thresholdLabel).toString(),
      ]),
      fields: {
        'account_id': accountHex,
        'admins': _adminMachineValue(admins),
        'new_threshold': newThreshold.toString(),
      },
      reviewFields: {
        'account_id': accountHex,
        'admins': _adminReviewValue(admins),
        'new_threshold': thresholdLabel,
      },
    );
  }

  static bool _isSystemSigner(String role, int mode) =>
      role == 'SYSTEM_ADINISTRATOR' || (mode == 0 && role == 'LR');

  static String _systemModeLabel(int mode) =>
      mode == 0 ? '法定代表人参与的严格多数' : '全体系统管理员签署';

  static bool _systemSigningTail(Uint8List bytes, int offset, int mode, {int? minimum}) {
    if (offset >= bytes.length) return false;
    final (count, size) = _decodeCompactU32(bytes, offset);
    if (size == 0 || count < (minimum ?? (mode == 0 ? 3 : 4)) || count > 1990) return false;
    offset += size;
    final approvals = <String>{};
    var representatives = 0;
    for (var i = 0; i < count; i++) {
      final role = _readRoleCode(bytes, offset);
      if (role == null || !_isSystemSigner(role.$1, mode) || role.$2 + 32 > bytes.length) return false;
      final account = _bytesToLowerHex(bytes.sublist(role.$2, role.$2 + 32));
      if (!approvals.add('${role.$1}:$account')) return false;
      if (role.$1 == 'LR') representatives++;
      final (length, prefix) = _decodeCompactU32(bytes, role.$2 + 32);
      if (prefix == 0 || !const [64, 3309, 5261].contains(length)) return false;
      offset = role.$2 + 32 + prefix + length;
    }
    return (mode == 0 ? representatives == 1 : representatives == 0) && _hasValidSigningTail(bytes, offset);
  }

  static DecodedPayload? _decodeSystemAppointment(Uint8List bytes, {required bool approval}) {
    if (bytes.length <= (approval ? 32 : 2)) return null;
    final mode = approval ? bytes[32] : bytes[1];
    if (mode > 1) return null;
    final cid = _readCidNumber(bytes, approval ? 33 : 2);
    if (cid == null || !_isStructuredInstitutionCid(cid.$1)) return null;
    var offset = cid.$2;
    String? role;
    String? person;
    if (!approval) {
      final actor = _readRoleCode(bytes, offset);
      if (actor == null || !_isSystemSigner(actor.$1, mode)) return null;
      role = actor.$1;
      offset = actor.$2;
    }
    if (offset >= bytes.length) return null;
    final kind = bytes[offset++];
    final details = <String>[_systemModeLabel(mode)];
    if (kind == 0) {
      details.add('法定代表人');
      if (offset >= bytes.length) return null;
      final change = bytes[offset++];
      if (change == 0) {
        final family = _readBoundedUtf8(bytes, offset);
        if (family == null) return null;
        final given = _readBoundedUtf8(bytes, family.$2);
        if (given == null) return null;
        final target = _readCidNumber(bytes, given.$2);
        if (target == null || !_isConfigurationPerson(target.$1)) return null;
        details.add('任命 ${family.$1}${given.$1} ${target.$1}');
        offset = target.$2;
      } else if (change == 1) {
        details.add('解除现任法定代表人');
      } else {
        return null;
      }
    } else if (kind == 1) {
      details.add('系统管理员');
      for (final label in ['解除', '任命']) {
        if (offset >= bytes.length) return null;
        final present = bytes[offset++];
        if (present > 1) return null;
        if (present == 1) {
          final target = _readCidNumber(bytes, offset);
          if (target == null || !_isConfigurationPerson(target.$1)) return null;
          details.add('$label ${target.$1}');
          offset = target.$2;
        }
      }
      if (details.length == 2) return null;
    } else if (kind == 2 || kind == 3) {
      final federal = cid.$1 == 'ZS001-FRG07-249474503-2026';
      final city = RegExp(r'-CREG[A-Z0-9]-').hasMatch(cid.$1);
      if (kind == 3 && !federal && !city) return null;
      final (count, size) = _decodeCompactU32(bytes, offset);
      if (size == 0 || count > (kind == 2 ? 99 : 1989) || (kind == 2 && count < 3)) return null;
      offset += size;
      details.add(kind == 2 ? '账户管理员完整名册' : '本局注册专员完整名册');
      final people = <String>{};
      if (count == 0) details.add('清空名册');
      for (var i = 0; i < count; i++) {
        final target = _readCidNumber(bytes, offset);
        if (target == null || !_isConfigurationPerson(target.$1) || !people.add(target.$1)) return null;
        offset = target.$2;
        if (kind == 3) {
          if (!target.$1.split('-')[1].startsWith('CTZN') || offset + 8 > bytes.length) return null;
          final start = _readU32Le(bytes, offset);
          final end = _readU32Le(bytes, offset + 4);
          offset += 8;
          if (city ? start <= 0 || end < start : start != 0 || end != 0) return null;
          details.add(city ? '${target.$1} · 任期 $start–$end' : target.$1);
        } else {
          details.add(target.$1);
        }
      }
    } else {
      return null;
    }
    if (offset + 40 > bytes.length) return null;
    final state = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final expiry = _readU64Le(bytes, offset + 32);
    if (expiry <= 0 || expiry > 253402300799) return null;
    offset += 40;
    if (approval) {
      final signer = _readRoleCode(bytes, offset);
      if (signer == null || !_isSystemSigner(signer.$1, mode)) return null;
      final cid = _readCidNumber(bytes, signer.$2);
      if (cid == null || !_isConfigurationPerson(cid.$1) || cid.$2 != bytes.length) return null;
      role = signer.$1;
      person = cid.$1;
    } else if (!_systemSigningTail(bytes, offset, mode)) {
      return null;
    }
    final action = approval ? 'system_appointment_approval' : (mode == 0 ? 'lr_administrators' : 'all_administrators');
    return DecodedPayload(action: action, summary: '系统岗位任免 ${cid.$1}', fields: {
      'cid_number': cid.$1, 'actor_cid_number': cid.$1, 'actor_role_code': role!,
      'governance_detail': details.join('；'), 'expected_state_hash': state,
      'authorization_expires_at': expiry.toString(),
      'signing_person_cid': ?person,
      if (approval) 'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
    });
  }

  static bool _isGrandpaInstitution(String cid) => RegExp(r'-(?:NRC|PRC)[A-Z0-9]{2}-').hasMatch(cid);

  static DecodedPayload? _decodeGrandpaKeyChange(Uint8List bytes, {required bool emergencyRecovery}) {
    final actor = _readCidNumber(bytes, 2);
    if (actor == null || !_isGrandpaInstitution(actor.$1)) return null;
    final role = _readRoleCode(bytes, actor.$2);
    if (role == null || role.$2 + 77 > bytes.length) return null;
    final offset = role.$2;
    final mode = bytes[offset];
    if (mode > 1 || !_isSystemSigner(role.$1, mode)) return null;
    final key = _bytesToLowerHex(bytes.sublist(offset + 33, offset + 65));
    final nonce = _readU64Le(bytes, offset + 65);
    final expiry = _readU32Le(bytes, offset + 73);
    if (expiry == 0 || !_systemSigningTail(bytes, offset + 77 + (emergencyRecovery ? 64 : 128), mode)) return null;
    return DecodedPayload(
      action: emergencyRecovery ? 'emergency_grandpakey_change' : 'grandpakey_change',
      summary: '机构 ${actor.$1} GRANDPA 密钥${emergencyRecovery ? '紧急更换' : '正常更换'}',
      fields: {'actor_cid_number': actor.$1, 'actor_role_code': role.$1, 'new_public_key': key,
        'proof_nonce': nonce.toString(), 'proof_expires_at': expiry.toString(), 'governance_detail': _systemModeLabel(mode)},
    );
  }

  static DecodedPayload? _decodeGrandpaApproval(Uint8List bytes) {
    final actor = _readCidNumber(bytes, 32);
    if (actor == null || !_isGrandpaInstitution(actor.$1)) return null;
    final submitter = _readRoleCode(bytes, actor.$2);
    if (submitter == null || submitter.$2 + 150 > bytes.length) return null;
    final offset = submitter.$2;
    final oldKey = _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64));
    final newKey = _bytesToLowerHex(bytes.sublist(offset + 64, offset + 96));
    final set = _readU64Le(bytes, offset + 96);
    final nonce = _readU64Le(bytes, offset + 104);
    final expiry = _readU32Le(bytes, offset + 112);
    final kind = bytes[offset + 116];
    final mode = bytes[offset + 117];
    if (kind > 1 || mode > 1 || expiry == 0 || oldKey == newKey || !_isSystemSigner(submitter.$1, mode)) return null;
    final role = _readRoleCode(bytes, offset + 150);
    if (role == null || !_isSystemSigner(role.$1, mode)) return null;
    final signer = _readCidNumber(bytes, role.$2);
    if (signer == null || !_isConfigurationPerson(signer.$1) || signer.$2 != bytes.length) return null;
    return DecodedPayload(action: 'grandpa_key_approval', summary: '批准 GRANDPA 密钥${kind == 1 ? '紧急更换' : '正常更换'}', fields: {
      'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)), 'actor_cid_number': actor.$1,
      'actor_role_code': role.$1, 'signing_person_cid': signer.$1, 'new_public_key': newKey,
      'proof_nonce': nonce.toString(), 'proof_expires_at': expiry.toString(),
      'governance_detail': '${_systemModeLabel(mode)}；原公钥 $oldKey；权威集 $set',
    });
  }

  // 按链端 SCALE 顺序遍历章、节、条和款，统计章数和条数。 / Walk chapters, sections, articles, and clauses in SCALE order to count chapters and articles.
  /// 跳过有界字节向量，失败返回 -1。 / Skip a bounded byte vector or return -1.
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

  static int? _readRegistrationRepresentativeName(
    Uint8List bytes, int offset, Map<String, String> fields,
    {required bool allowEmpty}
  ) {
    final family = _readInstitutionName(bytes, offset, allowEmpty: allowEmpty);
    if (family == null) return null;
    final given = _readInstitutionName(bytes, family.$2, allowEmpty: allowEmpty);
    if (given == null || family.$1.isEmpty != given.$1.isEmpty) return null;
    fields['representative_family_name'] = family.$1;
    fields['representative_given_name'] = given.$1;
    return given.$2;
  }

  /// 读取有界 UTF-8 文本。名称须符合链端的 128 字节和字符约束。 / Read bounded UTF-8 text and enforce the 128-byte name and character rules.
  static (String, int)? _readInstitutionName(Uint8List bytes, int offset, {bool allowEmpty = false}) {
    if (offset >= bytes.length) {
      return null;
    }
    final (length, prefix) = _decodeCompactU32(bytes, offset);
    final start = offset + prefix, end = start + length;
    if (prefix == 0 || (!allowEmpty && length == 0) || length > 128 || end > bytes.length) {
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

  /// 跳过可选有界字节向量，失败返回 -1。 / Skip an optional bounded byte vector or return -1.
  static int _skipOptionBoundedBytes(Uint8List bytes, int offset) {
    if (offset >= bytes.length) {
      return -1;
    }
    final tag = bytes[offset];
    offset += 1;
    if (tag == 0) {
      return offset;
    } // 空值 / None
    if (tag != 1) {
      return -1; // 非法可选标签 / Invalid option tag
    }
    return _skipBoundedBytes(bytes, offset);
  }

  /// 返回终止偏移、章数和条数。失败时偏移为 -1。 / Return final offset and chapter and article counts. Failure uses offset -1.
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
      // 章编号为 u32。 / The chapter number is u32.
      if (offset + 4 > bytes.length) {
        return (-1, 0, 0);
      }
      offset += 4;
      // 本地和英文章标题。 / Local and English chapter titles.
      offset = _skipBoundedBytes(bytes, offset);
      if (offset < 0) {
        return (-1, 0, 0);
      }
      offset = _skipOptionBoundedBytes(bytes, offset);
      if (offset < 0) {
        return (-1, 0, 0);
      }
      // 节列表。 / Sections.
      final (sectionCount, sectionCountSize) = _decodeCompactU32(bytes, offset);
      if (sectionCountSize == 0) {
        return (-1, 0, 0);
      }
      offset += sectionCountSize;

      for (var s = 0; s < sectionCount; s++) {
        if (offset + 4 > bytes.length) {
          return (-1, 0, 0);
        }
        offset += 4; // 节编号 / Section number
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
          offset += 4; // 条编号 / Article number
          offset = _skipBoundedBytes(bytes, offset); // 本地标题 / Local title
          if (offset < 0) {
            return (-1, 0, 0);
          }
          offset = _skipOptionBoundedBytes(bytes, offset); // 英文标题 / English title
          if (offset < 0) {
            return (-1, 0, 0);
          }
          offset = _skipBoundedBytes(bytes, offset); // 本地正文 / Local text
          if (offset < 0) {
            return (-1, 0, 0);
          }
          offset = _skipOptionBoundedBytes(bytes, offset); // 英文正文 / English text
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
            offset += 4; // 款编号 / Clause number
            offset = _skipBoundedBytes(bytes, offset); // 本地款文 / Local clause
            if (offset < 0) {
              return (-1, 0, 0);
            }
            offset = _skipOptionBoundedBytes(bytes, offset); // 英文款文 / English clause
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

  /// 议院列表保存机构 CID。 / The house list stores institution CIDs.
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

  /// 表决种类使用链端五个枚举索引。 / Vote types use the five Runtime enum indices.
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
        return null; // 拒绝未知枚举值 / Reject unknown enum values
    }
  }

  /// 法律层级沿用链端四个枚举值。 / Law tiers use the four Runtime enum values.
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

  // 制定法律 25.0 审阅法律层级、地区、议院、授权主体、表决方式和正文。 / Legislation 25.0 reviews tier, region, houses, authorization, vote type, and text.
  static DecodedPayload? _decodeProposeEnactLaw(Uint8List bytes) {
    if (bytes.length < 3) {
      return null;
    }
    var offset = 2;

    // 制定法律拒绝宪法层级 0。 / New legislation rejects constitutional tier 0.
    if (offset >= bytes.length) {
      return null;
    }
    final tierIndex = bytes[offset++];
    final tierLabel = _tierLabel(tierIndex);
    if (tierLabel == null || tierIndex == 0) {
      return null;
    }

    // 地域固定四字节，非法值不回落为默认地域。 / Regions are four bytes. Reject invalid regions without fallback.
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

    // 议院 CID 列表。 / House CIDs.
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

    // 表决类型为 u8。 / Vote type is u8.
    if (offset >= bytes.length) {
      return null;
    }
    final voteTypeIndex = bytes[offset++];
    final voteTypeLabel = _voteTypeLabel(voteTypeIndex);
    if (voteTypeLabel == null) {
      return null;
    }

    // 标题为有界字节向量。 / Title is a bounded byte vector.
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

    // 英文标题为可选有界字节向量。 / English title is an optional bounded byte vector.
    offset = _skipOptionBoundedBytes(bytes, offset);
    if (offset < 0) {
      return null;
    }

    // 统计章和条。 / Count chapters and articles.
    final (afterChapters, chapterCount, articleTotal) = _scanChapters(
      bytes,
      offset,
    );
    if (afterChapters < 0) {
      return null;
    }
    offset = afterChapters;

    // 生效时间为小端 u64 Unix 毫秒。 / Effective time is little-endian u64 Unix milliseconds.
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
            regionText, // 保留省市原码 / Preserve original province and city codes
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

  // 修法 25.1 绑定法律编号、授权主体、表决方式、修订正文及生效时间。 / Amendment 25.1 binds the law ID, authorization, vote type, revised text, and effective time.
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

  // 废法 25.2 绑定法律编号、授权主体和表决方式。 / Repeal 25.2 binds the law ID, authorization, and vote type.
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

  // 行政签署、会签和护宪终审共用 u128 提案号及赞成位。 / Executive signature, cosignature, and review share a u128 proposal ID and approval flag.
  static DecodedPayload? _decodeProposalApprove(
    Uint8List bytes, {
    required String action,
    required String summaryTemplate,
  }) {
    // 调用头、提案号和赞成位共 19 字节。 / Header, proposal ID, and approval total 19 bytes.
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

  // 代表表决 26.1 读取提案号、岗位码和赞成位。 / Representative vote 26.1 reads proposal ID, role, and approval.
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

  // 公投 26.2 读取提案号和赞成位。 / Referendum 26.2 reads proposal ID and approval.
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

  // 公民授权签署创世哈希、身份载荷、当前版本和期限。 / Citizen authorization signs genesis hash, identity payload, expected version, and expiry.
  static DecodedPayload? _decodeCitizenIdentityPayload(Uint8List bytes) {
    const genesisHashLen = 32;
    const trailerLen = 16; // 版本与期限各 8 字节 / Version and expiry are eight bytes each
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
          'authorization_expires_at': _formatUnixSeconds(expiresAt),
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
        'authorization_expires_at': _formatUnixSeconds(expiresAt),
      },
    );
  }

  static DecodedPayload? _decodeRealNameIdentity(
    Uint8List bytes, {
    required bool authorization,
  }) {
    final domain = utf8.encode('CID_REAL_NAME_V1');
    final fields = <String, String>{};
    var offset = 2;
    if (authorization) {
      if (bytes.length < domain.length + 32 || !_hasPrefix(bytes, domain)) {
        return null;
      }
      offset = domain.length + 32;
      fields['genesis_hash'] = _bytesToLowerHex(
        Uint8List.sublistView(bytes, domain.length, offset),
      );
    } else {
      final actor = _readCidNumber(bytes, offset);
      if (actor == null) return null;
      final role = _readRoleCode(bytes, actor.$2);
      if (role == null) return null;
      fields['actor_cid_number'] = actor.$1;
      fields['actor_role_code'] = role.$1;
      offset = role.$2;
    }
    final cid = _readCidNumber(bytes, offset);
    if (cid == null || cid.$2 + 32 > bytes.length) return null;
    fields['cid_number'] = cid.$1;
    fields['account_id'] = _bytesToLowerHex(
      Uint8List.sublistView(bytes, cid.$2, cid.$2 + 32),
    );
    final registrar = _readCidNumber(bytes, cid.$2 + 32);
    if (registrar == null || registrar.$2 + 32 > bytes.length) return null;
    if (!authorization && fields['actor_cid_number'] != registrar.$1) return null;
    fields['actor_cid_number'] = registrar.$1;
    fields['archive_commitment'] = _bytesToLowerHex(
      Uint8List.sublistView(bytes, registrar.$2, registrar.$2 + 32),
    );
    final province = _readRoleCode(bytes, registrar.$2 + 32);
    if (province == null || province.$1.length != 2) return null;
    final city = _readRoleCode(bytes, province.$2);
    if (city == null || city.$1.length > 16 || city.$2 + 16 > bytes.length) return null;
    fields['residence'] = '${province.$1}-${city.$1}';
    fields['expected_identity_version'] = _readU64Le(bytes, city.$2).toString();
    final expiresAt = _readU64Le(bytes, city.$2 + 8);
    fields['authorization_expires_at'] = expiresAt.toString();
    offset = city.$2 + 16;
    if (authorization) {
      if (offset != bytes.length) return null;
    } else {
      final (signatureLen, signatureLenSize) = _decodeCompactU32(bytes, offset);
      if (signatureLenSize == 0 || ![64, 5261].contains(signatureLen)) return null;
      if (!_hasCallDataEnd(bytes, offset + signatureLenSize + signatureLen)) return null;
    }
    return DecodedPayload(
      action: authorization ? 'citizen_real_name' : 'register_real_name_identity',
      summary: '实名认证：${cid.$1}',
      fields: fields,
      reviewFields: {
        for (final key in [
          'cid_number', 'account_id', 'actor_cid_number', 'actor_role_code',
          'archive_commitment', 'residence',
        ])
          key: ?fields[key],
        'authorization_expires_at': _formatUnixSeconds(expiresAt),
      },
    );
  }

  // 投票身份登记 10.0 读取操作人、岗位、公民载荷和签名。 / Voting identity registration 10.0 reads actor, role, citizen payload, and signature.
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

    // 载荷后追加两个 u64 防重放值。 / Two u64 replay-protection fields follow the payload.
    if (offset + 16 > bytes.length) {
      return null;
    }
    final identityVersion = _readU64Le(bytes, offset);
    final expiresAt = _readU64Le(bytes, offset + 8);
    offset += 16;

    final (signatureLen, signatureLenSize) = _decodeCompactU32(bytes, offset);
    final registrationEnvelope =
        action == 'register_voting_identity' && signatureLen == 5261;
    if (signatureLenSize == 0 || (signatureLen != 64 && !registrationEnvelope)) {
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
        'authorization_expires_at': _formatUnixSeconds(expiresAt),
      },
    );
  }

  // 升级竞选身份 10.1 读取操作人、岗位、参选载荷和签名。 / Candidate upgrade 10.1 reads actor, role, candidate payload, and signature.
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

    // 载荷后追加两个 u64 防重放值。 / Two u64 replay-protection fields follow the payload.
    if (offset + 16 > bytes.length) {
      return null;
    }
    final identityVersion = _readU64Le(bytes, offset);
    final expiresAt = _readU64Le(bytes, offset + 8);
    offset += 16;

    final (signatureLen, signatureLenSize) = _decodeCompactU32(bytes, offset);
    final registrationEnvelope =
        action == 'upgrade_to_candidate_identity' && signatureLen == 5261;
    if (signatureLenSize == 0 || (signatureLen != 64 && !registrationEnvelope)) {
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
        'authorization_expires_at': _formatUnixSeconds(expiresAt),
      },
    );
  }

  // 身份注销 10.4 读取操作人、岗位及被注销 CID。 / Identity revocation 10.4 reads actor, role, and revoked CID.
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

  /// 主账户签交易，两个副账户签授权。 / The main account signs the transaction. Both backups sign the authorization.
  static DecodedPayload? _decodeBindCall(Uint8List bytes, {required bool existing}) {
    final cid = _readCidNumber(bytes, 2);
    if (cid == null || !_isAnonymousCid(cid.$1) ||
        bytes[2] != (cid.$1.length << 2) ||
        (!existing && !_validSelfOccupyChecksum(cid.$1))) { return null; }
    var offset = cid.$2;
    if (offset + 64 + 8 > bytes.length) return null;
    final first = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final second = _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64));
    if (first == second) return null;
    offset += 64;
    final expiry = _readUnsignedU64(bytes, offset);
    final end = _readProofs(bytes, offset + 8, 2);
    if (expiry == BigInt.zero || end == null || !_hasValidSigningTail(bytes, end)) return null;
    return DecodedPayload(
      action: existing ? 'bind_backups' : 'self_occupy_cid',
      summary: existing ? '绑定两个副账户' : '注册公民 CID',
      fields: {
        'cid_number': cid.$1,
        'backup_accounts': '$first / $second',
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
        bytes[32] != (cid.$1.length << 2)) {
      return null;
    }
    final offset = cid.$2;
    if (offset + 105 != bytes.length || bytes[offset + 96] > 1) return null;
    final accounts = [for (var index = 0; index < 3; index++)
      _bytesToLowerHex(bytes.sublist(offset + index * 32, offset + (index + 1) * 32))];
    if (accounts.toSet().length != 3 || accounts.any(_isZeroWallet)) return null;
    final addBackups = bytes[offset + 96] == 1;
    final expiry = _readUnsignedU64(bytes, offset + 97);
    if (expiry == BigInt.zero) return null;
    return DecodedPayload(
      action: 'citizen_occupy',
      summary: addBackups ? '绑定副账户授权' : '注册公民 CID 钱包授权',
      fields: {
        'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
        'cid_number': cid.$1,
        'account_id': accounts.first,
        'backup_accounts': accounts.skip(1).join(' / '),
        'mode': addBackups ? 'backups' : 'occupy',
        'expires_at': expiry.toString(),
      },
      reviewFields: {
        'genesis_hash': _bytesToLowerHex(bytes.sublist(0, 32)),
        'cid_number': cid.$1,
        'account_id': accounts.first,
        'backup_accounts': accounts.skip(1).join(' / '),
        'expires_at': expiry.toString(),
      },
    );
  }

  static bool _isZeroWallet(String account) =>
      account == '0x'.padRight(66, '0');

  /// 解析换绑时签入的三个钱包位置。主钱包必须存在，两个副钱包须同时存在或为空。
  static ({List<String?> accounts, int next})? _readWalletRoster(Uint8List bytes, int offset) {
    final accounts = <String?>[];
    for (var index = 0; index < 3; index++) {
      if (offset >= bytes.length) return null;
      final flag = bytes[offset++];
      if (flag == 0) {
        accounts.add(null);
        continue;
      }
      if (flag != 1 || offset + 32 > bytes.length) return null;
      final account = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
      if (_isZeroWallet(account) || accounts.contains(account)) return null;
      accounts.add(account);
      offset += 32;
    }
    if (accounts[0] == null || (accounts[1] == null) != (accounts[2] == null)) return null;
    return (accounts: accounts, next: offset);
  }

  static Map<String, String>? _readRebindConsent(Uint8List bytes, int genesisOffset) {
    final cidOffset = genesisOffset + 32;
    final cid = _readCidNumber(bytes, cidOffset);
    if (cid == null || !_isAnonymousCid(cid.$1) ||
        bytes[cidOffset] != (cid.$1.length << 2)) {
      return null;
    }
    var offset = cid.$2;
    if (offset + 65 > bytes.length || bytes[offset] > 2) return null;
    final slot = bytes[offset++];
    final current = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
    final target = _bytesToLowerHex(bytes.sublist(offset + 32, offset + 64));
    final roster = _readWalletRoster(bytes, offset + 64);
    if (roster == null || roster.next + 8 != bytes.length ||
        roster.accounts[slot] != current || roster.accounts.contains(target) ||
        _isZeroWallet(target)) {
      return null;
    }
    final expiry = _readUnsignedU64(bytes, roster.next);
    if (expiry == BigInt.zero) return null;
    return {
      'genesis_hash': _bytesToLowerHex(bytes.sublist(genesisOffset, cidOffset)),
      'cid_number': cid.$1,
      'slot': '${slot + 1}',
      'current_account_id': current,
      'new_account_id': target,
      'account_id': roster.accounts[0]!,
      if (roster.accounts[1] != null)
        'backup_accounts': roster.accounts.skip(1).join(' / '),
      'expires_at': expiry.toString(),
    };
  }

  static DecodedPayload? _decodeRegistrarConsent(Uint8List bytes) {
    final fields = _readRebindConsent(bytes, 0);
    return fields == null ? null : DecodedPayload(
      action: 'citizen_rebind', summary: '注册局换绑钱包授权', fields: fields,
    );
  }

  static DecodedPayload? _decodeCidRebind(Uint8List bytes) {
    if (bytes.length < 34 || (bytes.first != 1 && bytes.first != 2)) return null;
    final review = _readRebindConsent(bytes, 1);
    if (review == null) return null;
    final dual = bytes.first == 2;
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
    final expiry = _readUnsignedU64(bytes, offset);
    if (expiry == BigInt.zero) return null;
    final end = _readProofs(bytes, offset + 8, 1);
    if (end == null || !_hasValidSigningTail(bytes, end)) return null;
    return DecodedPayload(
      action: dual ? 'dual_rebind_cid_account_id' : 'self_rebind_cid_account_id',
      summary: dual ? '提交双签更换' : '提交自签更换',
      fields: {
        'cid_number': cid.$1,
        'slot': '${slot + 1}',
        'new_account_id': ?target,
        'expires_at': expiry.toString(),
      },
    );
  }

  static bool _isAnonymousCid(String value) =>
      _isStructuredInstitutionCid(value) &&
      RegExp(r'^CN[0-9]{3}-(CTZN|NATP)[0-9]-').hasMatch(value);

  // 自助注册检查四字符机构码的校验位。 / Self-registration checks the four-character institution code’s check digit.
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

  // 代办占号 10.6 读取授权和新账户签名。注册局负责外层交易签名。 / Registrar reservation 10.6 reads authorization and new-account signature. The registrar signs the outer transaction.
  static DecodedPayload? _decodeOccupyCid(Uint8List bytes) {
    return _decodeOccupyOrRebind(
      bytes,
      action: 'occupy_cid',
      summaryPrefix: '注册局占号绑定',
      isRebind: false,
    );
  }

  // 代办换绑 10.7 绑定新账户、当前版本、期限和新账户签名。 / Registrar rebinding 10.7 binds the new account, revision, expiry, and new-account signature.
  static DecodedPayload? _decodeAdminRebindCidAccountId(Uint8List bytes) {
    return _decodeOccupyOrRebind(
      bytes,
      action: 'registrar_rebind_cid',
      summaryPrefix: '注册局换绑钱包账户',
      isRebind: true,
    );
  }

  /// 注册局代办占号。 / Registrar-assisted reservation.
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

    if (offset + 8 > bytes.length) {
      return null;
    }
    final expiresAt = _readU64Le(bytes, offset);
    if (expiresAt <= 0) {
      return null;
    }
    offset += 8;

    // 占号授权签名。 / Reservation authorization signature.
    final end = _readProofs(bytes, offset, isRebind ? 1 : 3);
    if (end == null || !_hasCallDataEnd(bytes, end)) {
      return null;
    }

    final accountHex = _bytesToLowerHex(
      accountId,
    ); // 已有 0x 前缀 / Already 0x-prefixed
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
        'expires_at': expiresAt.toString(),
      },
      reviewFields: <String, String>{
        'actor_cid_number': actorRead.$1,
        'actor_role_code': roleRead.$1,
        'cid_number': cidNumber,
        accountField: accountHex,
        'expires_at': expiresAt.toString(),
      },
    );
  }

  // CID 吊销 10.8 读取操作人、岗位和被吊销 CID。 / CID revocation 10.8 reads actor, role, and revoked CID.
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
    // 投票载荷包含账户、有效期和状态。 / Voting payload contains account, validity dates, and status.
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

    // 参选载荷末字段为小端 u32 出生日期 YYYYMMDD。 / The candidate payload ends with a little-endian u32 YYYYMMDD birth date.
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

  // 共用重试解码只读取小端 u128 提案号。具体动作由扫码请求指定。 / The shared retry decoder reads only a little-endian u128 proposal ID. The QR request specifies the action.
  static DecodedPayload? _decodeProposalIdOnly(
    Uint8List bytes, {
    required String action,
    required String summaryTemplate,
  }) {
    // 调用头加提案号共 18 字节。 / Header and proposal ID total 18 bytes.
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

  // 充值和提现金额为固定宽度 u128。账户按银行和外层签名钱包隔离。
  static DecodedPayload? _decodeOffbankAccount(Uint8List bytes) {
    final offbank = _readCidNumber(bytes, 2);
    if (offbank == null || !_isStructuredInstitutionCid(offbank.$1)) return null;
    var offset = offbank.$2;
    final index = bytes[1];
    final fields = {'offbank_cid_number': offbank.$1};
    var amount = BigInt.zero;
    if (index != PalletRegistry.closeOffbankCall) {
      if (offset + 16 > bytes.length) return null;
      amount = _readU128Le(bytes, offset);
      if (amount == BigInt.zero && index != 0) return null;
      fields['amount_yuan'] = '${_fenToYuan(amount)} $_unit';
      offset += 16;
    }
    if (index >= PalletRegistry.withdrawCall) {
      if (offset + 36 > bytes.length) return null;
      fields['deposit_id'] = _sequence(bytes, offset);
      fields['withdraw_id'] = _sequence(bytes, offset + 8);
      final fee = _readU128Le(bytes, offset + 16);
      final height = _readU32Le(bytes, offset + 32);
      if (height == 0 || (index == 3 && fee != BigInt.zero) ||
          (index == 2 && fields['withdraw_id'] == '0')) return null;
      fields['max_fee_yuan'] = '${_fenToYuan(fee)} $_unit';
      fields['approval_height'] = height.toString();
      final role = _readRoleCode(bytes, offset + 36);
      if (role == null || role.$2 + 32 >= bytes.length) return null;
      fields['actor_role_code'] = role.$1;
      offset = role.$2;
      fields['approval_signer'] = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
      final allocations = _readOffbankDebits(bytes, offset + 32, amount, fee);
      if (allocations == null) return null;
      if (index == PalletRegistry.withdrawCall) {
        fields['allocation_count'] = allocations.$2.toString();
      }
      offset = allocations.$1;
      final end = _readProofs(bytes, offset, 1);
      if (end == null) return null;
      fields['approval_signature'] = _bytesToLowerHex(bytes.sublist(offset + 2, end));
      offset = end;
    }
    if (!_hasValidSigningTail(bytes, offset)) return null;
    final action = QrActions.actionKeyForCode(0x1300 + index);
    if (action == null) return null;
    return DecodedPayload(action: action, fields: fields,
        summary: _text(GeneratedQrActionRegistry.actionLabelZhByKey[action]!));
  }

  static (int, int)? _readOffbankDebits(
      Uint8List bytes, int offset, BigInt amount, BigInt fee) {
    final (count, size) = _decodeCompactU32(bytes, offset);
    if (count < 0 || count > 128 || size != (count < 64 ? 1 : 2) ||
        offset + size + count * 64 > bytes.length) {
      return null;
    }
    offset += size;
    var previous = '';
    for (var i = 0; i < count; i++) {
      final source = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
      final principal = _readU128Le(bytes, offset + 32);
      final charge = _readU128Le(bytes, offset + 48);
      if (source.compareTo(previous) <= 0 ||
          (principal == BigInt.zero && charge == BigInt.zero)) {
        return null;
      }
      previous = source;
      amount -= principal;
      fee -= charge;
      offset += 64;
    }
    return amount == BigInt.zero && fee == BigInt.zero ? (offset, count) : null;
  }

  // 序号为无符号 u64，不能按有符号整数展示。
  static String _sequence(Uint8List bytes, int offset) {
    var value = BigInt.zero;
    for (var i = 7; i >= 0; i--) {
      value = (value << 8) + BigInt.from(bytes[offset + i]);
    }
    return value.toString();
  }

  // 批次逐项展示主体、地址、金额和手续费，拒绝重复地址及非规范长度。
  static DecodedPayload? _decodeSettlement(Uint8List bytes) {
    final offbank = _readCidNumber(bytes, 2);
    if (offbank == null || !_isStructuredInstitutionCid(offbank.$1)) return null;
    final role = _readRoleCode(bytes, offbank.$2);
    if (role == null || role.$2 + 72 >= bytes.length) return null;
    var offset = role.$2;
    final fields = {
      'actor_cid_number': offbank.$1,
      'actor_role_code': role.$1,
      'institution_account_id': _bytesToLowerHex(bytes.sublist(offset, offset + 32)),
      'batch_seq': _sequence(bytes, offset + 32),
      'batch_hash': _bytesToLowerHex(bytes.sublist(offset + 40, offset + 72)),
    };
    if (fields['batch_seq'] == '0') return null;
    offset += 72;
    final (count, size) = _decodeCompactU32(bytes, offset);
    if (count < 1 || count > 100000 || count * 66 > bytes.length - offset ||
        size != (count < 64 ? 1 : count < 16384 ? 2 : 4)) return null;
    offset += size;
    final seen = <String>{};
    final rows = <String>[];
    // 同行本金已入账，纯费用项只标识本行 0x07 清算账户，不产生转账。
    final prefix = _network?.cc58Format;
    final reserveAddress = prefix == null || prefix < 0 || prefix > 65535 ? null :
        _bytesToLowerHex(_qrDigest(Uint8List.fromList([
          ...ascii.encode('GMB'), 0x07, prefix & 255, prefix >> 8, ...ascii.encode(offbank.$1)
        ])));
    var principal = BigInt.zero;
    var income = BigInt.zero;
    for (var i = 0; i < count; i++) {
      if (offset >= bytes.length) return null;
      final kind = bytes[offset++];
      final cid = _readCidNumber(bytes, offset);
      if (kind > 2 || cid == null || cid.$2 + 64 > bytes.length ||
          (kind == 2 && cid.$1 == offbank.$1)) return null;
      offset = cid.$2;
      final address = _bytesToLowerHex(bytes.sublist(offset, offset + 32));
      final amount = _readU128Le(bytes, offset + 32);
      final fee = _readU128Le(bytes, offset + 48);
      if (!seen.add(address)) return null;
      principal += amount;
      income += fee;
      if ((principal + income).bitLength > 128 || (amount > BigInt.zero && address == reserveAddress)) return null;
      if (amount == BigInt.zero) {
        if (kind != 0 || cid.$1 != offbank.$1 || fee <= BigInt.zero || reserveAddress != address) return null;
        rows.add('本行纯手续费 ${offbank.$1} $address ${_fenToYuan(fee)} $_unit');
        offset += 64;
        continue;
      }
      final label = const ['机构', '个人', '跨行银行'][kind];
      rows.add('$label ${cid.$1} $address ${_fenToYuan(amount)} $_unit 手续费 ${_fenToYuan(fee)} $_unit');
      offset += 64;
    }
    final allocations = _readOffbankDebits(bytes, offset, principal, income);
    if (allocations == null) return null;
    offset = allocations.$1;
    final (proofCount, proofSize) = _decodeCompactU32(bytes, offset);
    if (proofCount < 1 || proofCount > 128 || proofSize != (proofCount < 64 ? 1 : 2)) return null;
    offset += proofSize;
    for (var i = 0; i < proofCount; i++) {
      if (offset + 33 >= bytes.length || bytes[offset + 32] > 1) return null;
      final isMandate = bytes[offset + 32] == 1;
      offset += 33;
      final (payloadLength, payloadSize) = _decodeCompactU32(bytes, offset);
      if (payloadLength < 1 || payloadLength > 512 ||
          payloadSize != (payloadLength < 64 ? 1 : 2)) return null;
      offset += payloadSize;
      if (offset + payloadLength >= bytes.length || _mandate(
          bytes.sublist(offset, offset + payloadLength),
          isMandate ? 'citizenpay_authorize' : 'offbank_pay') == null) return null;
      offset += payloadLength;
      final end = _readProofs(bytes, offset, 1);
      if (end == null || end >= bytes.length) return null;
      offset = end;
      final (count, size) = _decodeCompactU32(bytes, offset);
      if (count < 1 || count > 128 || size != (count < 64 ? 1 : 2) ||
          offset + size + 64 * count >= bytes.length) return null;
      offset += size + 64 * count;
    }
    final end = _readProofs(bytes, offset, 1);
    if (end == null || !_hasValidSigningTail(bytes, end)) return null;
    fields['batch_items'] = rows.join('\n');
    fields['allocation_count'] = allocations.$2.toString();
    fields['batch_signature'] = _bytesToLowerHex(bytes.sublist(offset + 2, end));
    return DecodedPayload(action: 'settle', summary: _text('清算行最终结算'), fields: fields);
  }

  // 端口从两个字节读取，最大值为 65535。
  static bool _validOffbankPort(int port) => port == 443 || port >= 1024;

  // 机构回执和最终交易共用登记字段。联署额外绑定出资钱包及执行序号。
  static DecodedPayload? _decodeRegisterOffbank(Uint8List bytes, {bool approval = false}) {
    final start = approval ? 32 : 0;
    if (bytes.length <= start + 2 || bytes[start] != 19 || bytes[start + 1] != 7) return null;
    final actor = _readCidNumber(bytes, start + 2);
    if (actor == null || !_isStructuredInstitutionCid(actor.$1)) return null;
    final role = _readRoleCode(bytes, actor.$2);
    if (role == null || !_isSystemSigner(role.$1, 0)) return null;
    var offset = role.$2;
    if (offset + (approval ? 32 : 0) >= bytes.length) return null;
    final payer = approval ? _bytesToLowerHex(bytes.sublist(offset, offset + 32)) : '交易签署钱包';
    if (approval) offset += 32;
    final (peer, next) = _readUtf8Vec(bytes, offset);
    if (peer == null || !RegExp(r'^12D3KooW[a-zA-Z0-9]{38,56}$').hasMatch(peer)) return null;
    final (domain, portAt) = _readUtf8Vec(bytes, next);
    if (domain == null || !RegExp(r'^[a-z0-9.-]{1,128}$').hasMatch(domain) || portAt + 58 >= bytes.length) return null;
    final port = bytes[portAt] | (bytes[portAt+1] << 8);
    final amount = _readU128Le(bytes, portAt+2);
    final state = _bytesToLowerHex(bytes.sublist(portAt+18,portAt+50));
    final expiry = _readU64Le(bytes, portAt+50);
    if (!_validOffbankPort(port) || amount < BigInt.from(100000000) || expiry <= 0) return null;
    offset = portAt+58;
    final fields = <String,String>{
      'actor_cid_number':actor.$1, 'actor_role_code':role.$1, 'peer_id':peer,
      'rpc_domain':domain,'rpc_port':'$port', 'amount_yuan':'${_fenToYuan(amount)} $_unit',
      'expected_state_hash':state,'expires_at':'$expiry',
      if (_offbankAccount(actor.$1,7) case final String address) 'recipient_account_id':address,
      'operation_fee_yuan':'${_fenToYuan(_transferFee(amount,false))} $_unit',
      'governance_detail':'发起岗位 ${role.$1}，出资及交易费由 $payer 支付',
    };
    if (approval) {
      if (offset+4 >= bytes.length) return null;
      final signer = _readRoleCode(bytes, offset+4);
      if (signer == null || !_isSystemSigner(signer.$1,0)) return null;
      final person = _readCidNumber(bytes, signer.$2);
      if (person == null || !_isConfigurationPerson(person.$1) || person.$2 != bytes.length) return null;
      fields.addAll({'genesis_hash':_bytesToLowerHex(bytes.sublist(0,32)), 'actor_role_code':signer.$1,
        'signing_person_cid':person.$1,'nonce':_readU32Le(bytes,offset).toString()});
    } else if (!_systemSigningTail(bytes,offset,0,minimum:2) &&
        !(role.$1 != 'LR' && _systemSigningTail(bytes,offset,1,minimum:2))) {
      return null;
    }
    return DecodedPayload(action:approval ? 'offbank_approval' : 'register_offbank',
      summary:'登记清算行 ${actor.$1}，注资 ${_fenToYuan(amount)} $_unit',fields:fields);
  }

  // 更新联署签署当前登记、原端点和目标端点，最终交易带同一机构的联署回执。
  static DecodedPayload? _decodeUpdateOffbankEndpoint(Uint8List bytes, {bool approval = false}) {
    final start = approval ? 32 : 0;
    if (bytes.length <= start + 2 || bytes[start] != 19 || bytes[start + 1] != 8) return null;
    final actor = _readCidNumber(bytes, start + 2);
    if (actor == null || !_isStructuredInstitutionCid(actor.$1)) return null;
    final role = _readRoleCode(bytes, actor.$2);
    if (role == null || !_isSystemSigner(role.$1, 0)) return null;
    var at = role.$2;
    final fields = <String,String>{'actor_cid_number':actor.$1,'actor_role_code':role.$1};
    var payer = '发起钱包';
    if (approval) {
      if (at + 32 >= bytes.length) return null;
      payer = _bytesToLowerHex(bytes.sublist(at, at + 32));
      final (peer, generation) = _readUtf8Vec(bytes, at + 32);
      if (peer == null || !RegExp(r'^12D3KooW[a-zA-Z0-9]{38,56}$').hasMatch(peer) ||
          generation + 32 >= bytes.length) return null;
      final (domain, portAt) = _readUtf8Vec(bytes, generation + 32);
      if (domain == null || !RegExp(r'^[a-z0-9.-]{1,128}$').hasMatch(domain) || portAt + 2 >= bytes.length) return null;
      final port = bytes[portAt] | (bytes[portAt + 1] << 8);
      if (!_validOffbankPort(port)) return null;
      fields.addAll({'genesis_hash':_bytesToLowerHex(bytes.sublist(0,32)),
        'peer_id':peer,'config_hash':_bytesToLowerHex(bytes.sublist(generation,generation+32)),
        'rpc_domain':domain,'rpc_port':'$port'});
      at = portAt + 2;
    }
    final (domain, portAt) = _readUtf8Vec(bytes, at);
    if (domain == null || !RegExp(r'^[a-z0-9.-]{1,128}$').hasMatch(domain) || portAt + 42 >= bytes.length) return null;
    final port = bytes[portAt] | (bytes[portAt + 1] << 8);
    final expiry = _readU64Le(bytes, portAt + 34);
    if (!_validOffbankPort(port) || expiry <= 0) return null;
    fields.addAll({'new_domain':domain,'new_port':'$port','expires_at':'$expiry',
      'expected_state_hash':_bytesToLowerHex(bytes.sublist(portAt+2,portAt+34)),
      'governance_detail':'发起岗位 ${role.$1}，交易费由 $payer 支付'});
    at = portAt + 42;
    if (approval) {
      if (at + 4 >= bytes.length) return null;
      final signer = _readRoleCode(bytes, at + 4);
      if (signer == null || !_isSystemSigner(signer.$1, 0)) return null;
      final person = _readCidNumber(bytes, signer.$2);
      if (person == null || !_isConfigurationPerson(person.$1) || person.$2 != bytes.length) return null;
      fields.addAll({'actor_role_code':signer.$1,'signing_person_cid':person.$1,
        'nonce':_readU32Le(bytes,at).toString()});
    } else if (!_systemSigningTail(bytes,at,0,minimum:2) &&
        !(role.$1!='LR' && _systemSigningTail(bytes,at,1,minimum:2))) {
      return null;
    }
    return DecodedPayload(action:approval?'offbank_endpoint':'update_offbank_endpoint',
      summary:_text('更新清算行 {arg0} 端点 → {arg1}:{arg2}',[actor.$1,domain,'$port']),fields:fields);
  }

  static String? _offbankAccount(String cid,int tag) {
    final prefix=_network?.cc58Format;
    if(prefix==null || prefix<0 || prefix>65535) return null;
    return _bytesToLowerHex(_qrDigest(Uint8List.fromList([...ascii.encode('GMB'),tag,prefix&255,prefix>>8,...ascii.encode(cid)])));
  }

  // 注销只允许全部余额归所属机构主账户，联署与最终调用均须完整审阅。
  static DecodedPayload? _decodeUnregisterOffbank(Uint8List bytes,{bool approval=false}) {
    final start=approval?32:0;
    if(bytes.length<=start+2 || bytes[start]!=19 || bytes[start+1]!=9) return null;
    final offbank=_readCidNumber(bytes,start+2);
    if(offbank==null || !_isStructuredInstitutionCid(offbank.$1)) return null;
    final role=_readRoleCode(bytes,offbank.$2);
    if(role==null || !_isSystemSigner(role.$1,0)) return null;
    var at=role.$2;
    var reserve=_offbankAccount(offbank.$1,7), main=_offbankAccount(offbank.$1,1);
    var payer='注销发起钱包';
    final fields=<String,String>{'actor_cid_number':offbank.$1,'actor_role_code':role.$1};
    if(approval){
      if(at+32>=bytes.length)return null;
      fields['genesis_hash']=_bytesToLowerHex(bytes.sublist(0,32));
      payer=_bytesToLowerHex(bytes.sublist(at,at+32));
      final (peer,next)=_readUtf8Vec(bytes,at+32);
      if(peer==null || !RegExp(r'^12D3KooW[a-zA-Z0-9]{38,56}$').hasMatch(peer))return null;
      final (domain,pos)=_readUtf8Vec(bytes,next);
      if(domain==null || !RegExp(r'^[a-z0-9.-]{1,128}$').hasMatch(domain) || pos+98>bytes.length)return null;
      final port=bytes[pos]|(bytes[pos+1]<<8);
      if (!_validOffbankPort(port)) return null;
      final from=_bytesToLowerHex(bytes.sublist(pos+34,pos+66));
      final to=_bytesToLowerHex(bytes.sublist(pos+66,pos+98));
      if(from==to || (reserve!=null && reserve!=from) || (main!=null && main!=to))return null;
      reserve=from;main=to;
      fields.addAll({'peer_id':peer,'rpc_domain':domain,'rpc_port':'$port','account_id':payer,
        'config_hash':_bytesToLowerHex(bytes.sublist(pos+2,pos+34))});
      at=pos+98;
    }
    if(reserve==null || main==null || at+56>=bytes.length)return null;
    final amount=_readU128Le(bytes,at), expiry=_readU64Le(bytes,at+48);
    if(expiry<=0)return null;
    fields.addAll({'source_account_id':reserve,'recipient_account_id':main,
      'amount_yuan':'${_fenToYuan(amount)} $_unit','expires_at':'$expiry',
      'expected_state_hash':_bytesToLowerHex(bytes.sublist(at+16,at+48)),
      'operation_fee_yuan':'${_fenToYuan(_transferFee(amount,false))} $_unit',
      'governance_detail':'全部余额转入所属机构主账户，$payer 支付本次交易费。'});
    at+=56;
    if(approval){
      if(at+4>=bytes.length)return null;
      final signer=_readRoleCode(bytes,at+4);
      if(signer==null || !_isSystemSigner(signer.$1,0))return null;
      final person=_readCidNumber(bytes,signer.$2);
      if(person==null || !_isConfigurationPerson(person.$1) || person.$2!=bytes.length)return null;
      fields.addAll({'proposer_role_code':role.$1,'actor_role_code':signer.$1,
        'signing_person_cid':person.$1,'nonce':_readU32Le(bytes,at).toString()});
    }else if(!_systemSigningTail(bytes,at,0,minimum:2) &&
        !(role.$1!='LR' && _systemSigningTail(bytes,at,1,minimum:2)))return null;
    return DecodedPayload(action:approval?'offbank_exit':'unregister_offbank',
      summary:'注销清算行 ${offbank.$1}，全部转出 ${_fenToYuan(amount)} $_unit',fields:fields);
  }

  // 清算费率提案 19.5 读取操作人、岗位、机构账户和新基点费率。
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

  /// 签名载荷固定尾部含两个版本、创世哈希、出生块哈希和元数据哈希空值。 / The signing tail contains two versions, genesis and birth hashes, and a None metadata hash.
  static const int _signingTailFixedLen = 73;

  /// 读取 immortal 签名尾。调用方须另核创世哈希和交易版本。 / Read the immortal signing tail. Callers verify genesis hash and transaction version separately.
  static SigningPayloadContext? readSigningPayloadContext(Uint8List bytes) {
    if (bytes.length < 2 + 1 + 1 + 1 + _signingTailFixedLen) {
      return null;
    }
    final fixedStart = bytes.length - _signingTailFixedLen;
    // 固定尾部前为禁用元数据哈希标志。 / Disabled metadata hashing precedes the fixed tail.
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

  /// 在 callEnd 后检查 immortal era、nonce、零 tip、禁用模式和 73 字节固定尾部。 / After callEnd, check immortal era, nonce, zero tip, disabled mode, and the 73-byte fixed tail.
  /// 出生块哈希须等于创世哈希，且尾部必须完整消费。 / Birth hash must equal genesis hash, and parsing must consume the whole tail.
  static bool _hasValidSigningTail(Uint8List bytes, int callEnd) {
    if (callEnd < 2 || callEnd >= bytes.length) {
      return false;
    }
    var offset = callEnd;
    // immortal era 编码为 0x00。 / Immortal era uses 0x00.
    if (bytes[offset] != 0x00) {
      return false;
    }
    offset += 1;
    // nonce 使用 Compact u32。 / Nonce uses Compact u32.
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
    // tip 使用 Compact u128。 / Tip uses Compact u128.
    final (tipValue, tipSize) = _decodeCompactBigInt(bytes, offset);
    // 签名前拒绝非零 tip。 / Reject nonzero tips before signing.
    if (tipValue == null || tipSize != 1 || tipValue != BigInt.zero) {
      return false;
    }
    offset += tipSize;
    // 元数据哈希禁用模式为 0x00。 / Disabled metadata hashing uses 0x00.
    if (offset >= bytes.length || bytes[offset] != 0x00) {
      return false;
    }
    offset += 1;
    if (bytes.length - offset != _signingTailFixedLen) {
      return false;
    }
    return readSigningPayloadContext(bytes) != null;
  }

  /// 部分 OnState 请求带裸调用，完整载荷仍校验尾部。 / Some OnState requests carry bare calls. Full payloads still validate the tail.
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

  /// 小写 0x 十六进制。 / Lowercase 0x hex.
  static String _bytesToLowerHex(Uint8List bytes) {
    return '0x${bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join()}';
  }

  /// Unix 秒转本地日期和时间。 / Convert Unix seconds to local date and time.
  static String _formatUnixSeconds(int seconds) =>
      _localTime(BigInt.from(seconds) * BigInt.from(1000)) ??
      _text('{arg0}（Unix秒）', [seconds.toString()]);

  static String? _localTime(BigInt milliseconds) {
    if (milliseconds.abs() > BigInt.from(8640000000000000)) return null;
    final local = DateTime.fromMillisecondsSinceEpoch(milliseconds.toInt());
    String two(int n) => n.toString().padLeft(2, '0');
    final offset = local.timeZoneOffset.inMinutes;
    final zone = "${offset < 0 ? '-' : '+'}${two(offset.abs() ~/ 60)}:${two(offset.abs() % 60)}";
    final fraction = local.millisecond == 0 ? '' : '.${local.millisecond.toString().padLeft(3, '0')}';
    return '${local.year.toString().padLeft(4, '0')}-${two(local.month)}-${two(local.day)} '
        '${two(local.hour)}:${two(local.minute)}:${two(local.second)}$fraction UTC$zone';
  }

  /// 发布授权绑定产品、平台、版本、源码、产物、回滚、期限和 nonce。 / Release approval binds product, platform, version, source, artifact, rollback, expiry, and nonce.
  /// 公民服务端动作 17 另含 Wrangler 配置哈希。拒绝尾随字节。 / CitizenServe action 17 adds the Wrangler config hash. Reject trailing bytes.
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

    // 钱包只接受已登记的其他产品发布授权。 / The wallet accepts release approvals only for other registered products.
    const productPlatforms = <String, Set<String>>{
      'citizenapp': {'ios', 'android'},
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

    // 产品中文名从固定表读取。 / Resolve Chinese product names from the fixed catalog.
    const productNamesZh = <String, String>{
      'citizenapp': '公民',
      'citizenserve': '公民服务端',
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

  /// 将 32 字节账户编码为 CC58。 / Encode a 32-byte account as CC58.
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

  /// 读取小端 u64，供原生 Dart 使用。 / Read little-endian u64 on native Dart.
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

  /// 校验个人多签成员变更阈值。 / Validate the threshold for personal multisig membership changes.


  /// 解码 SCALE `Compact<BigInt>` 并返回消耗字节数。 / Decode SCALE `Compact<BigInt>` and return bytes consumed.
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

  /// 解码 SCALE `Compact<u32>` 并返回消耗字节数。 / Decode SCALE `Compact<u32>` and return bytes consumed.
  static (int, int) _decodeCompactU32(Uint8List bytes, int offset) {
    final (value, size) = _decodeCompactBigInt(bytes, offset);
    return (value?.toInt() ?? 0, size);
  }

  /// 读取 SCALE 字节向量并解码 UTF-8。 / Decode a SCALE byte vector as UTF-8.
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

  /// 岗位码必须为非空 UTF-8，最多 64 字节。 / Role codes require nonempty UTF-8 up to 64 bytes.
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

  /// 成员编码顺序为账户、姓、名，按账户去重。 / Decode each member as account, family name, and given name. Deduplicate by account.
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

  /// 姓和名各最多 128 字节，公权资料允许为空。 / Each name part allows up to 128 bytes. Public records may leave them empty.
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

  /// 按 Runtime 顺序读取岗位名称、任期、席位、权限和 CID 任职。 / Read names, term, seats, permissions, and CID assignments in Runtime order.
  static (int, int)? _readRoleMutations(
    Uint8List bytes,
    int offset, {
    required bool isPublic,
    required List<String> details,
    bool presidential = false,
    bool creationOnly = false,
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
      if (creationOnly && variant != 0) return null;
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
          isPublic: isPublic,
          details: details,
          termRequired: termRequired,
        );
        if (assignments == null || assignments.$1 > seats || (presidential && assignments.$1 != 0)) {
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
        if (code == null || !seen.add(code.$1) || (presidential && !code.$1.startsWith('R_'))) {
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
          details.add(presidential ? '删除岗位${code.$1}并解除该岗任职' : '删除岗位${code.$1}');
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

  /// 同岗任职按人员 CID 去重。 / Deduplicate assignments by person CID within each role.
  static (int, int)? _readAssignmentTargets(
    Uint8List bytes,
    int offset, {
    bool registration = false,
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
      // 登记允许新注册局空引用或沿用原来源。链状态由 Runtime 核验。 / Registration allows an empty new registry reference or the existing source. Runtime verifies state.
      if (registration && refLength == 0 && source != 1) {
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
    Set<String> blockedRoles = const {},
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
      if (role == null || blockedRoles.contains(role.$1) || !seen.add(role.$1)) {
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
      if (assignments == null || (role.$1 == 'ACCOUNT_ADMINISTRATOR' && assignments.$1 < 3)) {
        return null;
      }
      offset = assignments.$2;
      details.add(
        '岗位${role.$1}的完整任职集合（${assignments.$1}人）：${roleDetails.join('；')}',
      );
    }
    return (count, offset);
  }

  /// 离线核验人员 CID 类型和布局，Runtime 核验绑定和授权。 / Review person CID type and layout offline. Runtime verifies binding and authorization.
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

  /// 拒绝越界、截断和非法 UTF-8。 / Reject out-of-bounds lengths, truncation, and invalid UTF-8.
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

  static DecodedCidAccountAuthorizationTemplate?
  readCidOccupyAuthorizationTemplate(Uint8List bytes) {
    final decoded = _decodeBindingConsent(bytes);
    if (decoded == null || decoded.fields['mode'] != 'occupy') return null;
    final fields = decoded.fields;
    final expiry = int.tryParse(fields['expires_at']!);
    if (expiry == null || expiry <= 0) return null;
    return DecodedCidAccountAuthorizationTemplate._(
      payload: bytes, genesisHash: fields['genesis_hash']!,
      cidNumber: fields['cid_number']!, currentAccountId: null,
      authorizedAccounts: [fields['account_id']!, ...fields['backup_accounts']!.split(' / ')],
      expiresAt: expiry,
    );
  }

  static DecodedCidAccountAuthorizationTemplate?
  readCidRebindAuthorizationTemplate(Uint8List bytes) {
    final fields = _readRebindConsent(bytes, 0);
    if (fields == null) return null;
    final expiry = int.tryParse(fields['expires_at']!);
    if (expiry == null || expiry <= 0) return null;
    return DecodedCidAccountAuthorizationTemplate._(
      payload: bytes, genesisHash: fields['genesis_hash']!,
      cidNumber: fields['cid_number']!, currentAccountId: fields['current_account_id']!,
      authorizedAccounts: [fields['new_account_id']!], expiresAt: expiry,
    );
  }


  /// CID 须为非空 ASCII，最多 32 字节，并从载荷显式读取。 / Read a nonempty ASCII CID up to 32 bytes directly from the payload.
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

  /// 可选 CID 只接受 0 或 1 标签。 / Optional CIDs accept only tags 0 and 1.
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

  /// 岗位凭证只接受公权类别 0 和私权类别 1。 / Role credentials accept public kind 0 and private kind 1.
  static bool _roleAccessKindMatchesCode(String code, int kind) {
    if (InstitutionCode.isPublicLegal(code) ||
        InstitutionCode.isFixedGovernance(code)) {
      return kind == 0;
    }
    if (InstitutionCode.isPrivateLegal(code)) {
      return kind == 1;
    }
    // 非法人实体可由上层路由到任一机构类别。 / Higher layers may route unincorporated entities to either institution kind.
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

  /// 将分显示为带千分位的元。 / Format fen as grouped yuan.
  static String _fenToYuan(BigInt fen) {
    final decimals = _network?.tokenDecimals;
    if (decimals == null || decimals < 0 || decimals > 18) {
      return _text('{arg0}（最小单位）', [fen.toString()]);
    }
    return _decimalAmount(fen, decimals, group: true);
  }

  // 原始数量始终按整数换算。跨链审阅同时列出未分组的最小单位。
  static String _decimalAmount(BigInt amount, int decimals, {required bool group}) {
    final factor = BigInt.from(10).pow(decimals);
    final negative = amount.isNegative ? '-' : '';
    final value = amount.abs();
    final digits = (value ~/ factor).toString();
    final whole = !group ? digits : digits.replaceAllMapped(
      RegExp(r'(\d)(?=(\d{3})+(?!\d))'),
      (match) => '${match[1]},',
    );
    return decimals == 0
        ? '$negative$whole'
        : '$negative$whole.${(value % factor).toString().padLeft(decimals, '0')}';
  }

  /// 缩短地址显示。 / Shorten addresses for display.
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
  // 公共字段按业务角色排列。其余字段沿用动作声明顺序，条件项沿用解码顺序。
  static const _first = [
    'system',
    'cid_number', 'actor_cid_number', 'signing_person_cid', 'actor_role_code',
    'proposer_role_code', 'voter_role_code', 'representative_person_cid',
    'parent_cid_number', 'executive_cid_number', 'legislature_cid_number',
    'offbank_cid_number', 'recipient_offbank_cid', 'payer_cid', 'source_cid',
    'recipient_kind', 'recipient_cid_number', 'account_id', 'current_account_id',
    'new_account_id', 'backup_accounts', 'institution_account_id',
    'personal_account_id', 'payer_account_id', 'source_account_id',
    'recipient_account_id', 'network', 'token', 'asset', 'recv_address',
    'input_asset', 'output_asset', 'amount_yuan', 'transfer_amount',
    'pay_amount', 'coin_fen', 'amount_in', 'amount_out', 'amount_in_max',
    'amount_out_min', 'fee_yuan', 'max_fee_yuan', 'operation_fee_yuan',
    'execution_fee_yuan',
  ];
  static const _last = [
    'issued_at', 'effective_at', 'expires_at', 'authorization_expires_at',
    'valid_until_ms', 'approval_height', 'proof_expires_at',
    'fee_policy', 'fee_payer_description', 'operation_fee_payer_description',
    'execution_fee_payer_description', 'transfer_fee_notice', 'swap_fee_notice',
    'login_scope', 'funding_scope', 'offline_scope',
  ];

  static bool _usesSignerAccount(String action) =>
      const {'transfer', 'batch', 'batch_all', 'force_batch', 'crosschain_send',
        'transfer_foreign', 'swap_exact_in', 'swap_exact_out', 'self_occupy_cid'}.contains(action) ||
      action.startsWith('citizenpay_');

  // 只投影已核验的字段。签名和复核始终读取原请求，不反向解析展示文字。
  OfflineSignVerification _accepted(SignReviewRequest request, String actionLabel,
      {DecodedPayload? decoded, ReviewNetwork? network}) {
    final raw = decoded?.fields ?? const <String, String>{};
    final fields = decoded?.reviewFields ?? const <String, String>{};
    final action = decoded?.action ?? '';
    final genesis = raw['genesis_hash'];
    final destination = raw['destination_genesis_hash'];
    final issuer = raw['asset_origin'];
    final signer = request.signerAccountId;
    final cross = action == 'crosschain_send';
    final recipient = cross ? context.registeredNetwork(destination) : network;
    final entries = <ReviewEntry>[];

    void add(String key, String value, {String? label}) {
      if (value.isEmpty) return;
      final name = label ?? GeneratedQrActionRegistry.fieldLabelForKey(key)!;
      entries.add((key: key, label: context.formatText(name), value: value));
    }

    final operation = fields['action_type'];
    add('action_type', operation == null || operation == actionLabel
        ? actionLabel : '$actionLabel · $operation');
    if (genesis != null) {
      add('genesis_hash', network?.title ?? genesis, label: cross ? '转出链' : '所属链');
    }
    if (fields['chain_id'] case final String id) {
      if (id != network?.id) add('chain_id', id);
    }
    if (destination != null) add('destination_genesis_hash', recipient?.title ?? destination);
    if (issuer != null && issuer != genesis) {
      add('asset_origin', issuer == destination ? context.formatText('目标链')
          : context.registeredNetwork(issuer)?.title ?? issuer, label: '资产发行链');
    }
    add('signer_public_key', context.accountAddress(signer, network));
    if (decoded == null) {
      // 仅登记的升级摘要路径可到达这里，不能由摘要推断所属链。
      add('wasm_hash', request.payloadHex, label: '升级签名摘要');
    } else {
      final declared = GeneratedQrActionRegistry.requiredFieldsByCode[request.action]!;
      final order = <String>{..._first, ...declared, ...fields.keys}
        ..removeAll(_last)
        ..addAll(_last);
      for (final key in order) {
        final value = fields[key];
        if (value == null || value.isEmpty) continue;
        // 已展示的公共身份不重复输出。不同业务角色即使同地址也保留。
        if (key == 'action_type' || key == 'genesis_hash' || key == 'chain_id' ||
            key == 'destination_genesis_hash' || key == 'asset_origin' ||
            key == 'signer_public_key' || (key == 'asset_description' && issuer != null)) {
          continue;
        }
        if (key == 'account_id' && value == signer &&
            (action == 'login' || action == 'mls_device_bind' || _usesSignerAccount(action))) {
          continue;
        }
        if (key == 'account_id' || key.endsWith('_account_id')) {
          add(key, context.accountAddress(value, key == 'recipient_account_id' ? recipient : network));
        } else if (key == 'backup_accounts') {
          add(key, value.split(' / ').map((id) => context.accountAddress(id, network)).join(' / '));
        } else if (key == 'approve') {
          add(key, context.formatText(value == 'true' ? '赞成' : '反对'));
        } else if (key == 'immediate' || key == 'recipient_kind') {
          add(key, context.formatText(value));
        } else {
          add(key, _displayTime(request, key, raw[key]) ?? value);
        }
      }
    }
    return OfflineSignVerification(
      status: SignDecisionStatus.normal, decoded: decoded, actionLabel: actionLabel,
      network: network, recipientNetwork: recipient,
      entries: List.unmodifiable(entries),
    );
  }

  // 只转换协议明确声明的时间，区块高度和序号保持整数。
  String? _displayTime(SignReviewRequest request, String key, String? raw) {
    if (raw == null) return null;
    final action = request.action;
    final bool milliseconds;
    switch (key) {
      case 'issued_at':
      case 'effective_at':
      case 'valid_until_ms':
        milliseconds = true;
      case 'authorization_expires_at':
        milliseconds = action == QrActions.citizenPayPayoutApproval ||
            (action >> 8) == (QrActions.fromDecodedAction('citizenpay_once') >> 8);
      case 'expires_at':
        // 广场按已核验的封套期限确定单位，不能按时间戳位数猜测。
        milliseconds = action == QrActions.mlsDeviceBind ||
            action == QrActions.fromDecodedAction('crosschain_send') ||
            (action == QrActions.squareAccountAction && raw != request.expiresAt.toString());
      default:
        return null;
    }
    final n = BigInt.tryParse(raw);
    if (n == null) return null;
    return PayloadDecoder._localTime(milliseconds ? n : n * BigInt.from(1000)) ??
        context.formatText(milliseconds ? '{arg0}（Unix毫秒）' : '{arg0}（Unix秒）', [raw]);
  }

  OfflineSignVerification verifyPayload(
    SignReviewRequest request, {
    String? accountId,
  }) {
    final body = request;
    // 审阅时核对所选账户。 / Verify the selected account during review.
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
      final system = loginSystemName(body.payloadBytes);
      final offbank = _offbankSystem(body.payloadBytes);
      final offbankNetwork = context.registeredNetwork(offbank?.$1);
      final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
      final expiry = request.expiresAt ?? 0;
      if (system == null || (offbank != null && (
          !_loginId.hasMatch(request.requestId ?? '') ||
          !RegExp(r'^0x[0-9a-f]{64}$').hasMatch(body.signerAccountId) ||
          expiry <= now || expiry > now + maxQrRequestLifetimeSeconds ||
          offbankNetwork == null ||
          (context.network != null && context.network!.genesisHash != offbank.$1)))) {
        return OfflineSignVerification(
          decoded: null,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("登录二维码载荷无效"),
        );
      }
      return _accepted(
        request, qrActionLabel,
        network: offbankNetwork,
        decoded: DecodedPayload(
          action: 'login',
          summary: context.formatText("登录$system"),
          fields: {
            'system': context.formatText(system),
            if (offbank != null) ...{
              'genesis_hash': offbank.$1,
              'offbank_cid_number': offbank.$2,
              'login_scope': context.formatText('仅查询和准备办理'),
            },
            'account_id': body.signerAccountId,
            'expires_at': '${request.expiresAt}',
          },
        ),
      );
    }
    // 升级二维码携带 32 字节待签摘要。Wasm 调用留在发起端。 / Upgrade QR carries a 32-byte signing digest. The Wasm call stays with the requester.
    if (QrActions.isRuntimeHashOnly(body.action)) {
      if (body.payloadBytes.length == 32) {
        return _accepted(request, qrActionLabel);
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

    // 目标链由请求确定。 / The request determines the destination chain.
    final payloadContext = QrActions.isChainAction(body.action)
        ? PayloadDecoder.readSigningPayloadContext(body.payloadBytes)
        : null;
    ReviewNetwork? network = payloadContext == null
        ? null : context.registeredNetwork(payloadContext.genesisHash);
    var decoded = PayloadDecoder.decode(
      body.payloadHex,
      expectedAction: QrActions.actionKeyForCode(body.action),
      context: context.withNetwork(network),
    );
    final domainGenesis = decoded?.fields['genesis_hash'];
    if (network == null && domainGenesis != null) {
      network = context.registeredNetwork(domainGenesis);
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
        (decoded.fields['account_id'] != body.signerAccountId ||
            network == null || network.genesisHash != domainGenesis ||
            (context.network != null && context.network!.genesisHash != domainGenesis))) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("充值目标账户或所属链不符，已拒绝签名"),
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

    if (const {'institution_configuration_approval', 'configure_public_institution',
        'configure_private_institution', 'institution_appointment_approval',
        'presidential_configuration_approval', 'configure_presidential_institution',
        'appoint_public_institution', 'appoint_private_institution',
        'federal_registry_appointment_approval', 'city_registry_appointment_approval', 'local_role_approval'}.contains(decoded.action)) {
      final expiry = int.tryParse(decoded.fields['authorization_expires_at'] ?? '');
      if (network == null || expiry == null ||
          expiry <= DateTime.now().millisecondsSinceEpoch ~/ 1000 ||
          ((decoded.action == 'institution_configuration_approval' || decoded.action == 'institution_appointment_approval' || decoded.action == 'local_role_approval' || decoded.action == 'presidential_configuration_approval' || decoded.action == 'federal_registry_appointment_approval' || decoded.action == 'city_registry_appointment_approval') &&
              (body.expiresAt == null || body.expiresAt! > expiry))) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("配置签署期限或目标链无效，已拒绝签名"),
        );
      }
    }

    if (decoded.action == 'offbank_key_change') {
      final expiry=int.tryParse(decoded.fields['expires_at'] ?? '');
      final now=DateTime.now().millisecondsSinceEpoch ~/ 1000;
      if (network==null || network.genesisHash!=domainGenesis || expiry==null ||
          expiry<=now || expiry>now+GeneratedQrActionRegistry.maxRequestLifetimeSeconds ||
          body.expiresAt!=expiry || body.requestId!=decoded.fields['request_id'] ||
          body.signerAccountId!=decoded.fields['signer_public_key']) {
        return OfflineSignVerification(decoded:decoded,status:SignDecisionStatus.reject,
          actionLabel:qrActionLabel,rejectReason:context.formatText('清算行密钥变更授权无效'));
      }
    }
    if (const {'offbank_approval','register_offbank','offbank_exit','unregister_offbank',
      'offbank_endpoint','update_offbank_endpoint'}.contains(decoded.action)) {
      final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
      final expiry = int.tryParse(decoded.fields['expires_at'] ?? '');
      if (network == null || expiry == null || expiry <= now ||
          expiry > now + GeneratedQrActionRegistry.maxRequestLifetimeSeconds ||
          (const {'offbank_approval','offbank_exit','offbank_endpoint'}.contains(decoded.action) && (body.expiresAt != expiry || network.genesisHash != domainGenesis))) {
        return OfflineSignVerification(decoded:decoded,status:SignDecisionStatus.reject,
          actionLabel:qrActionLabel,rejectReason:context.formatText('清算行联署的链或期限无效'));
      }
    }
    if (decoded.action == 'self_registration_approval' || decoded.action == 'self_registration') {
      final registrationExpiry = decoded.fields['authorization_expires_at'];
      final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
      final expiry = registrationExpiry == null ? null : int.tryParse(registrationExpiry);
      if (network == null || (expiry == null || expiry <= now) ||
          (decoded.action == 'self_registration_approval' &&
              (decoded.fields['account_id'] != body.signerAccountId || body.expiresAt == null || body.expiresAt != expiry))) {
        return OfflineSignVerification(decoded: decoded, status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel, rejectReason: context.formatText('自主注册签名的账户、链或期限无效'));
      }
    }

    if (decoded.action == 'offbank_pay' || decoded.action.startsWith('citizenpay_') || decoded.action == 'sign_org_payout') {
      final expected = decoded.fields['citizenpay_expected_signer'];
      final payout = decoded.action == 'citizenpay_orgout' || decoded.action == 'sign_org_payout' || decoded.action == 'citizenpay_perout' ||
          decoded.action == 'citizenpay_payout_approval';
      final expiry = int.tryParse(decoded.fields['authorization_expires_at'] ?? '');
      final invalidPayout = payout &&
          (expiry == null || expiry <= DateTime.now().millisecondsSinceEpoch ||
              (decoded.action != 'citizenpay_orgout' && decoded.action != 'sign_org_payout' && payloadContext != null && payloadContext.genesisHash != domainGenesis));
      final mandate = decoded.action == 'offbank_pay' || decoded.action == 'citizenpay_authorize';
      final limit = int.tryParse(decoded.fields['valid_until_ms'] ?? '') ?? 0;
      final now = DateTime.now().millisecondsSinceEpoch;
      if (network == null || invalidPayout ||
          (mandate && (request.expiresAt == null || request.expiresAt! <= now ~/ 1000 || request.expiresAt! > limit ~/ 1000 ||
              limit <= now || limit > now + 600000 || context.registeredNetwork(domainGenesis)?.genesisHash != domainGenesis ||
              (context.network != null && context.network!.genesisHash != domainGenesis))) ||
          (expected != null && expected != body.signerAccountId)) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("授权账户或期限与签名请求不符，已拒绝签名"),
        );
      }
    }

    // 同钱包兑换的收款方必须是付款账户。 / Same-wallet swaps must pay back to the funding account.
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

    if (body.action == QrActions.cidRebind) {
      final fields = decoded.fields;
      final expiry = BigInt.tryParse(fields['expires_at'] ?? '');
      final eligible = fields['mode'] == 'dual'
          ? body.signerAccountId != fields['current_account_id'] &&
              [fields['account_id'], ...?fields['backup_accounts']?.split(' / ')]
                  .contains(body.signerAccountId)
          : fields['current_account_id'] == body.signerAccountId;
      if (!eligible || expiry == null ||
          expiry <= BigInt.from(DateTime.now().millisecondsSinceEpoch ~/ 1000)) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: '换绑签名账户或授权期限不符',
        );
      }
    }

    if (QrActions.isSelfAccountDomainAction(body.action)) {
      final expiry = BigInt.tryParse(decoded.fields['expires_at'] ?? '');
      final signerAllowed = body.action == QrActions.citizenOccupy
          ? [
              if (decoded.fields['mode'] == 'occupy')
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
        // 自助占号的签名账户来自外层请求，签名前须核对所选账户。 / Self-reservation gets the signer from the request. Verify the selected account before signing.
        if (_usesSignerAccount(decoded.action)) 'account_id': body.signerAccountId,
        // 调用 9 的新账户来自交易来源。 / Call 9 takes the new account from the transaction origin.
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
      // 签名域沿用请求中的创世哈希。 / Use the request’s genesis hash for domain signing.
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
        body.action == QrActions.onstateConfirm) {
      final field = body.action == QrActions.onstateConfirm
          ? 'account_id'
          : 'signer_public_key';
      if (decoded.fields[field] != body.signerAccountId ||
          (body.action == QrActions.onstateConfirm &&
              decoded.fields['expires_at'] != request.expiresAt.toString())) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("授权账户或期限与签名请求不符，已拒绝签名"),
        );
      }
    }
    if (const {'residence_approval', 'registration_approval', 'change_residence',
        'update_private_institution_info'}.contains(decoded.action)) {
      final approval = !QrActions.isChainAction(body.action);
      final expiry = int.tryParse(decoded.fields['authorization_expires_at'] ?? '');
      final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
      if (network == null || expiry == null || expiry <= now ||
          expiry > now + maxQrRequestLifetimeSeconds ||
          (approval && (decoded.fields['account_id'] != body.signerAccountId ||
              network.genesisHash != domainGenesis || expiry != request.expiresAt ||
              (context.network != null && context.network!.genesisHash != domainGenesis)))) {
        return OfflineSignVerification(decoded: decoded, status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText('签名账户、所属链或期限不符'));
      }
    }
    final identityAuthorization = {
      QrActions.citizenIdentity,
      QrActions.citizenRealName,
      QrActions.registerVotingIdentity,
      QrActions.upgradeToCandidateIdentity,
      QrActions.registerRealNameIdentity,
    }.contains(body.action);
    if (identityAuthorization &&
        (request.expiresAt == null ||
            int.tryParse(decoded.fields['authorization_expires_at'] ?? '') !=
                request.expiresAt ||
            (body.action == QrActions.citizenRealName &&
                decoded.fields['account_id'] != body.signerAccountId))) {
      return OfflineSignVerification(
        decoded: decoded,
        status: SignDecisionStatus.reject,
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("授权账户或期限与签名请求不符，已拒绝签名"),
      );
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
    if (body.action == QrActions.mlsDeviceBind) {
      final payloadSigner = decoded.fields['account_id'];
      final issuedAtMillis = int.tryParse(decoded.fields['issued_at'] ?? '');
      final expiresAtMillis = int.tryParse(decoded.fields['expires_at'] ?? '');
      final envelopeExpiry = request.expiresAt;
      final expiryMatches = envelopeExpiry != null && (expiresAtMillis == null
          ? issuedAtMillis != null &&
              envelopeExpiry == issuedAtMillis ~/ 1000 + maxQrRequestLifetimeSeconds
          : envelopeExpiry <= expiresAtMillis ~/ 1000);
      if (payloadSigner != body.signerAccountId || !expiryMatches) {
        return OfflineSignVerification(
          decoded: decoded,
          status: SignDecisionStatus.reject,
          actionLabel: qrActionLabel,
          rejectReason: context.formatText("MLS登记账户或有效期与签名请求不一致，已拒绝签名"),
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
        body.action == QrActions.citizenserveCloudflarePublish) {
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
        actionLabel: qrActionLabel,
        rejectReason: context.formatText("签名字段缺少中文名称，已拒绝签名"),
      );
    }

    return _accepted(request, qrActionLabel, decoded: decoded, network: network);
  }
}

final _loginId = RegExp(r'^[0-9a-f]{64}$');

DecodedPayload? _decodeOffbankKeyChange(List<int> raw) {
  if (raw.length > 2048) return null;
  final value = jsonDecode(utf8.decode(raw));
  const names = {'chain','cid','peer','registration','old','next','operation','id','expires','author'};
  if (value is! Map<String,dynamic> || value.keys.toSet().length != names.length ||
      !names.every(value.containsKey)) return null;
  bool hash(Object? v) => v is String && RegExp(r'^0x[0-9a-f]{64}$').hasMatch(v);
  final cid=value['cid'], peer=value['peer'], operation=value['operation'], expiry=value['expires'];
  if (cid is! String || !_validOffbankCid(cid) ||
      peer is! String || !RegExp(r'^[1-9A-HJ-NP-Za-km-z]{20,64}$').hasMatch(peer) ||
      !hash(value['chain']) || !hash(value['registration']) || !hash(value['old']) ||
      !hash(value['author']) || value['author']==value['old'] ||
      value['id'] is! String || !RegExp(r'^[A-Za-z0-9_-]{1,128}$').hasMatch(value['id'] as String) ||
      expiry is! int || expiry<=0 || operation!='replace' ||
      !hash(value['next']) || value['next']==value['old']) return null;
  return DecodedPayload(action:'offbank_key_change', summary:'更换清算行节点签名钱包', fields:{
    'genesis_hash':value['chain'] as String,'actor_cid_number':cid,'peer_id':peer,
    'source_account_id':value['old'] as String,
    'recipient_account_id':value['next'] as String,
    'governance_detail':'更换节点清算签名钱包',
    'expires_at':expiry.toString(),'request_id':value['id'] as String,'signer_public_key':value['author'] as String,
  });
}

bool _validOffbankCid(String cid) =>
    PayloadDecoder._isStructuredInstitutionCid(cid) &&
    const ['SFGF', 'UNIN'].contains(PayloadDecoder._registrationKind(cid));

(String, String)? _offbankSystem(List<int> payload) {
  if (payload.any((b) => b > 127)) return null;
  final parts = ascii.decode(payload).split('/');
  if (parts.length != 3 || parts.first != 'offbank' ||
      !RegExp(r'^0x[0-9a-f]{64}$').hasMatch(parts[1]) ||
      !_validOffbankCid(parts[2])) return null;
  return (parts[1], parts[2]);
}

/// 从登录二维码的准确载荷读取受支持的应用名称。 / Read the supported application name from the exact login payload.
String? loginSystemName(List<int> payload) {
  if (_offbankSystem(payload) != null) return '清算行';
  return switch (utf8.decode(payload, allowMalformed: true)) {
    'onstate' => '链上中国平台',
    'https://private.crcfrcn.com' => '私权机构工作台',
    'https://offbank.crcfrcn.com' => '清算行经营工作台',
    'https://personal.crcfrcn.com' => '个人应用',
    'https://food.tuyulove.com' => '途遇餐饮',
    'https://hotel.tuyulove.com' => '途遇酒店',
    'https://ticket.tuyulove.com' => '途遇票务',
    'https://tour.tuyulove.com' => '途遇旅行',
    'https://factory.tuyulove.com' => '途遇厂家',
    _ => null,
  };
}

/// 返回待签原文。链交易用各端账户绑定的 V5 原语。 / Build the signing preimage. Chain transactions use the client’s account-bound V5 primitive.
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
        (_offbankSystem(payload) != null && (!_loginId.hasMatch(id) || expires <= 0 || expires > 253402300799)) ||
        loginSystemName(payload) == null) {
      throw const FormatException('登录签名请求无效');
    }
    final system = utf8.decode(payload);
    return Uint8List.fromList(
      utf8.encode('QR_V1|2|$id|$system|$expires|${accountId.substring(2)}'),
    );
  }
  Uint8List message(int tag, Uint8List bytes) =>
      _qrDigest(Uint8List.fromList([0x47, 0x4d, 0x42, tag, ...bytes]));
  if (action == QrActions.topup) {
    return Uint8List.fromList(payload);
  }
  if (action == QrActions.localRoleApproval) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('onstate-local-role'), ...payload]));
  }
  if (action == QrActions.cityRegistryAppointmentApproval) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('city-registry-appointment'), ...payload]));
  }
  if (action == QrActions.federalRegistryAppointmentApproval) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('federal-registry-appointment'), ...payload]));
  }
  if (action == QrActions.systemAppointmentApproval) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('manage-appointment'), ...payload]));
  }
  if (GeneratedQrActionRegistry.actionCodeForKey('self_registration_approval') == action) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('private-registration-approval-v1'), ...payload]));
  }
  if (action == GeneratedQrActionRegistry.actionCodeForKey('offbank_key_change')) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('offbank/node-key-change/v2'), ...payload]));
  }
  if (action == GeneratedQrActionRegistry.actionCodeForKey('offbank_endpoint')) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('offbank/endpoint/v1'), ...payload]));
  }
  if (action == GeneratedQrActionRegistry.actionCodeForKey('offbank_exit')) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('offbank/exit/v1'), ...payload]));
  }
  if (action == GeneratedQrActionRegistry.actionCodeForKey('offbank_approval')) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('offbank/register/v1'), ...payload]));
  }
  if (action == QrActions.grandpaKeyApproval) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('manage-grandpa-key-approval'), ...payload]));
  }
  if (action == QrActions.institutionAppointmentApproval) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('institution-appointment'), ...payload]));
  }
  if (action == QrActions.institutionConfigurationApproval) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('institution-configuration'), ...payload]));
  }
  if (action == QrActions.presidentialConfigurationApproval) {
    return _qrDigest(Uint8List.fromList([...ascii.encode('presidential-configuration'), ...payload]));
  }
  if (action == 34) throw const FormatException('签名动作已停用');
  if (action == QrActions.offbankPay || action == QrActions.citizenPayAuthorize) {
    final decoded = PayloadDecoder.decode(request.payloadHex,
        expectedAction: QrActions.actionKeyForCode(action),
        context: ReviewContext(networkByGenesis: (_) => null, encodeAddress: (_, __) => throw const FormatException()));
    if (decoded == null || decoded.fields['payer_account_id'] != accountId ||
        request.expiresAt == null || request.expiresAt! <= 0 ||
        request.expiresAt! > int.parse(decoded.fields['valid_until_ms']!) ~/ 1000) {
      throw const FormatException('无效的公民付授权请求');
    }
    return message(action == QrActions.offbankPay ? 0x29 : 0x27, payload);
  }
  if (action == QrActions.citizenPayPayoutApproval) {
    return message(0x26, payload);
  }
  if (action == QrActions.citizenIdentity || action == QrActions.citizenRealName) {
    return message(0x10, payload);
  }
  if (action == GeneratedQrActionRegistry.actionCodeForKey('residence_approval')) {
    return message(0x10, payload);
  }
  if (action == GeneratedQrActionRegistry.actionCodeForKey('registration_approval')) {
    return _qrDigest(payload);
  }
  if (action == QrActions.cidRebind) {
    return message(0x11, payload);
  }
  if (QrActions.isSelfAccountDomainAction(action)) {
    return message(action == QrActions.citizenOccupy ? 0x12 : 0x1f, payload);
  }
  if (action == QrActions.onstateConfirm) {
    return message(0x20, payload);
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
