// 验证共享地区解析、资源继承、动态参数和标准格式化。
import 'package:language/language.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  test('菜单使用共享国家顺序，设备支持列表保持原有匹配用途', () {
    final menu = Language.menuLocales
        .map((locale) => locale.toLanguageTag())
        .toList();
    expect(menu.length, 116);
    expect(
      menu.toSet(),
      Language.supportedLocales.map((locale) => locale.toLanguageTag()).toSet(),
    );
    expect(menu.take(5), ['zh', 'bo', 'ug', 'zh-HK', 'zh-TW']);
    expect(menu.indexOf('en-CA'), lessThan(menu.indexOf('en-GB')));
    expect(menu.indexOf('fr-CA'), menu.indexOf('en-CA') + 1);
    expect(
      Language.resolveDeviceLocales([const Locale('en', 'AU')]),
      const Locale('en', 'AU'),
    );
  });
  test('116种地区语言覆盖82种语言，所有设置文案均有值', () {
    expect(Language.supportedLocales.length, 116);
    expect(
      Language.supportedLocales.map((v) => v.languageCode).toSet().length,
      82,
    );
    for (final locale in Language.supportedLocales) {
      final strings = lookupAppStrings(locale);
      expect(strings.languageName, isNotEmpty);
      expect(strings.setLanguage, isNotEmpty);
      expect(strings.followSystem, isNotEmpty);
      expect(strings.applicationSettings, isNotEmpty);
      expect(strings.networkSettings, isNotEmpty);
      expect(strings.chinaCitizenChain, isNotEmpty);
      expect(strings.citizenChain('SYNTHETIC'), contains('SYNTHETIC'));
    }
    expect(
      Language.parseTag('zh-Hant-TW'),
      const Locale.fromSubtags(
        languageCode: 'zh',
        scriptCode: 'Hant',
        countryCode: 'TW',
      ),
    );
    for (final tag in ['', 'zh_CN', 'en-hello', 'en-US-US']) {
      expect(() => Language.parseTag(tag), throwsFormatException);
    }
  });
  test('付款和收款角色分开，地区变体继承业务译文，敏感数值保持原样', () {
    final es = lookupAppStrings(const Locale('es'));
    final mx = lookupAppStrings(const Locale('es', 'MX'));
    final en = lookupAppStrings(const Locale('en'));
    expect(mx.payerAddress, es.payerAddress);
    expect(mx.recipientAddress, es.recipientAddress);
    final hk = lookupAppStrings(const Locale('zh', 'HK'));
    final tw = lookupAppStrings(const Locale('zh', 'TW'));
    expect(hk.recipientAddressHint, tw.recipientAddressHint);
    expect(hk.signingSecondsLeft(3), tw.signingSecondsLeft(3));
    expect(hk.networkSettings, '選擇網絡');
    expect(en.uiLogOutUser, 'Delete service account');
    expect(en.uiLoggingOutWillImmediately, contains('cannot be recovered'));
    expect(en.uiAfterSubscribingTheBlockchain, contains('CitizenCoin'));
    expect(en.payerAddress, 'Payer address');
    expect(en.recipientAddress, 'Recipient address');
    const address = '0x0123abc';
    expect(en.payerAddressValue(address), 'Payer address: $address');
    expect(en.recipientAddressValue(address), 'Recipient address: $address');
    expect(en.estimatedFeeValue('1.00', 'GMB'), 'Estimated fee: 1.00 GMB');
    expect(en.signingSecondsLeft(1), 'Signing request expires in 1 second');
    expect(en.signingSecondsLeft(3), 'Signing request expires in 3 seconds');
    expect(
      Language.resolveDeviceLocales([const Locale('zz')]),
      const Locale('en'),
    );
  });
  test('所有地区保留签名审阅的付款人、收款人、金额和原备注', () {
    const payer = 'SYNTHETIC_PAYER_CC58';
    const recipient = 'SYNTHETIC_RECIPIENT_CC58';
    const amount = '97.05';
    const fee = '1.07';
    const memo = '保留原文 {arg3}';
    const currency = 'GMB';
    for (final locale in Language.supportedLocales) {
      final strings = lookupAppStrings(locale);
      final from = strings.payerAddressValue(payer);
      final to = strings.recipientAddressValue(recipient);
      expect(from, contains(payer), reason: '$locale');
      expect(to, contains(recipient), reason: '$locale');
      expect(from, isNot(contains(recipient)), reason: '$locale');
      expect(to, isNot(contains(payer)), reason: '$locale');
      expect(
        from.replaceFirst(payer, ''),
        isNot(to.replaceFirst(recipient, '')),
        reason: '$locale',
      );
      expect(from, contains(strings.payerAddress), reason: '$locale');
      expect(to, contains(strings.recipientAddress), reason: '$locale');
      final payingAccount = strings.payerAccountValue(payer);
      final recipientAccount = strings.recipientAccountValue(recipient);
      expect(payer.allMatches(payingAccount), hasLength(1), reason: '$locale');
      expect(
        recipient.allMatches(recipientAccount),
        hasLength(1),
        reason: '$locale',
      );
      expect(
        payingAccount.replaceFirst(payer, ''),
        isNot(recipientAccount.replaceFirst(recipient, '')),
        reason: '$locale',
      );
      expect(strings.walletEnterRecoveryPhrase, isNotEmpty, reason: '$locale');
      expect(strings.walletBackUpYourRecovery, isNotEmpty, reason: '$locale');
      expect(strings.walletThePaymentResultIs, isNotEmpty, reason: '$locale');
      final backupNotice = strings.walletCitizenappDoesNotStore;
      expect(backupNotice.split('\n'), hasLength(3), reason: '$locale');
      final walletKeyWarning = strings.anyoneWhoObtainsThis;
      final accountKeyWarning = strings.anyoneWhoObtainsThis110;
      expect(accountKeyWarning, isNot(walletKeyWarning), reason: '$locale');
      expect(accountKeyWarning.split('\n\n'), hasLength(2), reason: '$locale');
      final coin = locale.languageCode == 'zh'
          ? (locale.scriptCode == 'Hant' ||
                    ['HK', 'TW', 'MO'].contains(locale.countryCode)
                ? '公民幣'
                : '公民币')
          : 'CitizenCoin';
      expect(
        strings.reviewCitizencoin('987'),
        contains('987.00'),
        reason: '$locale',
      );
      expect(
        strings.reviewCitizencoin('987'),
        contains(coin),
        reason: '$locale',
      );
      expect(
        strings.reviewEstimatedCitizencoinAmount,
        contains(coin),
        reason: '$locale',
      );
      expect(
        strings.walletEnterRecoveryPhrase,
        isNot(strings.walletConfirmWalletPassword),
        reason: '$locale',
      );
      const walletName = 'SYNTHETIC_WALLET_NAME';
      const accountCount = '75311';
      final deletion = strings.walletDeletingRemovesAllAccounts(
        walletName,
        accountCount,
      );
      expect(walletName.allMatches(deletion), hasLength(1), reason: '$locale');
      expect(
        accountCount.allMatches(deletion),
        hasLength(1),
        reason: '$locale',
      );
      expect(
        RegExp(
          r'\bRMB\b|人民币|人民幣|人民元|Nhân dân tệ|РМБ',
          caseSensitive: false,
        ).hasMatch(strings.uiAfterSubscribingTheBlockchain),
        isFalse,
        reason: '$locale',
      );
      final review = Language.reviewText(
        strings,
        '第{arg0}笔\n收款地址：{arg1}\n金额：{arg2} {arg3}\n备注：{arg4}\n成功时手续费：{arg5} {arg6}',
        ['7', recipient, amount, currency, memo, fee, currency],
      );
      for (final value in [recipient, amount, memo, fee]) {
        expect(value.allMatches(review), hasLength(1), reason: '$locale');
      }
      expect(currency.allMatches(review), hasLength(2), reason: '$locale');
      expect(review, isNot(contains(payer)), reason: '$locale');
    }
  });
  test('审阅译文保留动态支付值，未知模板保留原值，原生原因区分用途', () {
    final en = lookupAppStrings(const Locale('en'));
    const amount = '1.00';
    const address = '0x12345678';
    const memo = '备注{arg0}';
    final detail = Language.reviewText(en, '转账 {arg0} {arg1} 给 {arg2}{arg3}', [
      amount,
      'GMB',
      address,
      ', memo: $memo',
    ]);
    expect(detail, 'Transfer 1.00 GMB to 0x12345678, memo: 备注{arg0}');
    expect(Language.reviewText(en, '收款账户', const []), 'Recipient account');
    expect(Language.reviewText(en, '付款金额', const []), 'Payment amount');
    expect(
      Language.reviewText(en, 'Unknown {arg0}', const [address]),
      'Unknown $address',
    );
    expect(en.authenticateToAddAccounts, isNot(en.authenticateWalletOperation));
  });
  test('公开消息访问支持手机和桌面ID，动态值保持原样，缺参拒绝', () {
    const value = "SYNTHETIC {arg1} ' <tag>\n";
    expect(
      Language.get('en', 'walletCopiedValue', {'arg0': value}),
      '$value copied',
    );
    expect(
      Language.get('zh', 'walletCopiedValue', {'arg0': value}),
      '${value}已复制',
    );
    expect(
      Language.get('en', 'walletPinAttempts', {'arg0': 0}),
      'Incorrect PIN. 0 attempts remaining',
    );
    expect(Language.get('en', '取消'), 'Cancel');
    expect(Language.get('zh', '取消'), '取消');
    expect(() => Language.get('en', 'walletPinAttempts'), throwsArgumentError);
    expect(
      () => Language.get('en', 'SYNTHETIC_UNKNOWN_KEY'),
      throwsArgumentError,
    );
    expect(Language.countryOf(const Locale('zh', 'CN')), 'CN');
    expect(
      Language.countryOf(
        const Locale.fromSubtags(languageCode: 'zh', scriptCode: 'Hant'),
      ),
      'TW',
    );
    expect(Language.countryOf(const Locale('en', 'US')), 'US');
  });
}
