// Flutter未内置ps的Cupertino译文；只补本App缺失项，不修改Flutter或其它产品。 / Supply this App's missing Pashto Cupertino localization without changing Flutter or other products.
import 'package:flutter/cupertino.dart';
import 'package:intl/intl.dart' as intl;
import 'package:intl/date_symbol_data_local.dart';

class PashtoCupertinoDelegate extends LocalizationsDelegate<CupertinoLocalizations> {
  const PashtoCupertinoDelegate();
  @override
  bool isSupported(Locale locale) => locale.languageCode == 'ps';
  @override
  Future<CupertinoLocalizations> load(Locale locale) async {
    await initializeDateFormatting('ps');
    return const PashtoCupertino();
  }
  @override
  bool shouldReload(PashtoCupertinoDelegate old) => false;
}

class PashtoCupertino extends DefaultCupertinoLocalizations {
  const PashtoCupertino();
  String number(int value, [String pattern = '0']) => intl.NumberFormat(pattern, 'ps').format(value);
  @override String datePickerYear(int yearIndex) => number(yearIndex);
  @override String datePickerMonth(int monthIndex) => intl.DateFormat.MMMM('ps').format(DateTime(2024, monthIndex));
  @override String datePickerStandaloneMonth(int monthIndex) => datePickerMonth(monthIndex);
  @override String datePickerDayOfMonth(int dayIndex, [int? weekDay]) => weekDay == null ? number(dayIndex) : '${intl.DateFormat.E('ps').format(DateTime(2024, 1, weekDay))} ${number(dayIndex)}';
  @override String datePickerHour(int hour) => number(hour);
  @override String datePickerHourSemanticsLabel(int hour) => '${number(hour)} بجې';
  @override String datePickerMinute(int minute) => number(minute, '00');
  @override String datePickerMinuteSemanticsLabel(int minute) => '${number(minute)} دقیقې';
  @override String datePickerMediumDate(DateTime date) => intl.DateFormat.MMMEd('ps').format(date);
  @override DatePickerDateOrder get datePickerDateOrder => DatePickerDateOrder.dmy;
  @override DatePickerDateTimeOrder get datePickerDateTimeOrder => DatePickerDateTimeOrder.date_time_dayPeriod;
  @override String get anteMeridiemAbbreviation => intl.DateFormat.jm('ps').dateSymbols.AMPMS.first;
  @override String get postMeridiemAbbreviation => intl.DateFormat.jm('ps').dateSymbols.AMPMS.last;
  @override String get todayLabel => 'نن';
  @override String get alertDialogLabel => 'خبرتیا';
  @override String tabSemanticsLabel({required int tabIndex, required int tabCount}) => 'ټب ${number(tabIndex)} له ${number(tabCount)} څخه';
  @override String timerPickerHour(int hour) => number(hour);
  @override String timerPickerMinute(int minute) => number(minute);
  @override String timerPickerSecond(int second) => number(second);
  @override String timerPickerHourLabel(int hour) => hour == 1 ? 'ساعت' : 'ساعتونه';
  @override List<String> get timerPickerHourLabels => const ['ساعت', 'ساعتونه'];
  @override String timerPickerMinuteLabel(int minute) => 'دقیقې';
  @override List<String> get timerPickerMinuteLabels => const ['دقیقې'];
  @override String timerPickerSecondLabel(int second) => 'ثانیې';
  @override List<String> get timerPickerSecondLabels => const ['ثانیې'];
  @override String get cutButtonLabel => 'غوڅول';
  @override String get copyButtonLabel => 'کاپي';
  @override String get pasteButtonLabel => 'پېسټ';
  @override String get clearButtonLabel => 'پاکول';
  @override String get noSpellCheckReplacementsLabel => 'بدیلونه ونه موندل شول';
  @override String get selectAllButtonLabel => 'ټول وټاکئ';
  @override String get lookUpButtonLabel => 'ولټوئ';
  @override String get searchWebButtonLabel => 'وېب ولټوئ';
  @override String get shareButtonLabel => 'شریکول…';
  @override String get searchTextFieldPlaceholderLabel => 'لټون';
  @override String get modalBarrierDismissLabel => 'بندول';
  @override String get menuDismissLabel => 'غورنۍ بنده کړئ';
  @override String get cancelButtonLabel => 'لغوه';
  @override String get backButtonLabel => 'شاته';
  @override String get expansionTileExpandedHint => 'د تړلو لپاره دوه ځله ټک وکړئ';
  @override String get expansionTileCollapsedHint => 'د پراخولو لپاره دوه ځله ټک وکړئ';
  @override String get expansionTileExpandedTapHint => 'وتړئ';
  @override String get expansionTileCollapsedTapHint => 'د نورو جزئیاتو لپاره پراخ کړئ';
  @override String get expandedHint => 'پراخ شوی';
  @override String get collapsedHint => 'تړل شوی';
}
