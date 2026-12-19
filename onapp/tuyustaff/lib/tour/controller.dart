// 协调旅游产品、团期和订单筛选分页，执行确认与取消。 / Coordinate filtering and pagination of travel products, departures, and orders, and perform confirmation and cancellation.

import 'package:flutter/foundation.dart';
import 'package:tuyustaff/tour/model.dart';
import 'package:tuyustaff/tour/repository.dart';

enum TourStatus { loading, ready, loadingMore, acting, failed }

final class TourController extends ChangeNotifier {
  TourController(this.repository);

  static const pageSize = 25;

  final TourDataSource repository;
  bool _disposed = false;
  TourStatus status = TourStatus.loading;
  List<TourProduct> products = const [];
  List<TourDeparture> departures = const [];
  List<TourBookingSummary> bookings = const [];
  int bookingTotal = 0;
  String? selectedProductId;
  String? selectedBookingStatus;
  String bookingSearch = '';
  String? dateFrom;
  String? dateTo;
  Object? error;

  bool get isActing => status == TourStatus.acting;
  bool get canLoadMore => bookings.length < bookingTotal;

  List<TourDeparture> get upcomingDepartures {
    final now = DateTime.now();
    final today = DateTime(now.year, now.month, now.day);
    final result = departures
        .where((departure) {
          final date = DateTime.tryParse(departure.dateLocal);
          return date == null || !date.isBefore(today);
        })
        .toList(growable: false);
    result.sort((left, right) => left.startsAt.compareTo(right.startsAt));
    return result;
  }

  Future<void> initialize() async {
    status = TourStatus.loading;
    error = null;
    _notify();
    try {
      final productPage = await repository.loadProducts();
      products = productPage.items;
      departures = await repository.loadDepartures();
      await _loadBookings(reset: true);
      status = TourStatus.ready;
    } on Object catch (caught) {
      error = caught;
      status = TourStatus.failed;
    }
    _notify();
  }

  Future<void> refresh() async {
    status = TourStatus.loading;
    _notify();
    try {
      departures = await repository.loadDepartures(
        productId: selectedProductId,
      );
      await _loadBookings(reset: true);
      error = null;
      status = TourStatus.ready;
    } on Object catch (caught) {
      error = caught;
      status = TourStatus.failed;
    }
    _notify();
  }

  Future<void> selectProduct(String? productId) async {
    selectedProductId = productId?.isEmpty == true ? null : productId;
    await refresh();
  }

  Future<void> applyBookingFilters({
    required String search,
    String? bookingStatus,
    String? from,
    String? to,
  }) async {
    bookingSearch = search.trim();
    selectedBookingStatus = bookingStatus?.isEmpty == true
        ? null
        : bookingStatus;
    dateFrom = from;
    dateTo = to;
    status = TourStatus.loading;
    _notify();
    try {
      await _loadBookings(reset: true);
      error = null;
      status = TourStatus.ready;
    } on Object catch (caught) {
      error = caught;
      status = TourStatus.failed;
    }
    _notify();
  }

  Future<void> loadMoreBookings() async {
    if (!canLoadMore || status != TourStatus.ready) return;
    status = TourStatus.loadingMore;
    _notify();
    try {
      await _loadBookings(reset: false);
      error = null;
    } on Object catch (caught) {
      error = caught;
    }
    status = TourStatus.ready;
    _notify();
  }

  Future<TourBookingBundle> loadBookingBundle(String bookingId) =>
      repository.loadBookingBundle(bookingId);

  Future<TourActionOutcome?> confirmBooking(String bookingId, {String? note}) =>
      _action(() => repository.confirmBooking(bookingId, note: note));

  Future<TourActionOutcome?> cancelBooking(String bookingId, {String? note}) =>
      _action(() => repository.cancelBooking(bookingId, note: note));

  Future<TourActionOutcome?> _action(
    Future<TourActionOutcome> Function() operation,
  ) async {
    if (isActing) return null;
    status = TourStatus.acting;
    error = null;
    _notify();
    final TourActionOutcome outcome;
    try {
      outcome = await operation();
    } on Object catch (caught) {
      error = caught;
      status = TourStatus.ready;
      _notify();
      return null;
    }
    // 原版已确认写入时，列表刷新失败仍应把业务回执交给员工。
    try {
      await _loadBookings(reset: true);
      status = TourStatus.ready;
    } on Object catch (caught) {
      error = caught;
      status = TourStatus.failed;
    }
    _notify();
    return outcome;
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  Future<void> _loadBookings({required bool reset}) async {
    final offset = reset ? 0 : bookings.length;
    final page = await repository.loadBookings(
      search: bookingSearch,
      status: selectedBookingStatus,
      productId: selectedProductId,
      dateFrom: dateFrom,
      dateTo: dateTo,
      offset: offset,
      limit: pageSize,
    );
    bookings = reset ? page.items : [...bookings, ...page.items];
    bookingTotal = page.total;
  }

  String productName(String productId) {
    for (final product in products) {
      if (product.id == productId) return product.name;
    }
    return productId;
  }
}
