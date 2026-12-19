// 协调酒店选择、房态查询、预订创建及入住退房和保洁更新。 / Coordinate hotel selection, room-availability queries, booking creation, check-in, check-out, and housekeeping updates.

import 'package:flutter/foundation.dart';
import 'package:tuyustaff/hotel/model.dart';
import 'package:tuyustaff/hotel/repository.dart';

enum HotelStatus { loading, ready, acting, failed }

final class HotelController extends ChangeNotifier {
  HotelController(this.repository);

  final HotelDataSource repository;
  HotelStatus status = HotelStatus.loading;
  List<HotelProperty> properties = const [];
  HotelProperty? property;
  HotelSnapshot? snapshot;
  HotelAvailability? availability;
  HotelBookingOptions? bookingOptions;
  Object? error;
  bool _disposed = false;

  bool get isActing => status == HotelStatus.acting;

  Future<void> initialize() async {
    status = HotelStatus.loading;
    error = null;
    _notify();
    try {
      properties = await repository.loadProperties();
      if (properties.isEmpty) {
        throw const HotelRepositoryException(
          HotelRepositoryFailure.invalidResponse,
        );
      }
      property = properties.first;
      await _loadPropertyData();
      status = HotelStatus.ready;
    } on Object catch (caught) {
      error = caught;
      status = HotelStatus.failed;
    }
    _notify();
  }

  Future<void> selectProperty(String name) async {
    if (status == HotelStatus.loading || isActing) return;
    final selected = properties.where((item) => item.name == name);
    if (selected.isEmpty || selected.first.name == property?.name) return;
    property = selected.first;
    status = HotelStatus.loading;
    _notify();
    try {
      await _loadPropertyData();
      error = null;
      status = HotelStatus.ready;
    } on Object catch (caught) {
      error = caught;
      status = HotelStatus.failed;
    }
    _notify();
  }

  Future<void> refresh() async {
    if (property == null) return;
    status = HotelStatus.loading;
    _notify();
    try {
      await _loadPropertyData();
      error = null;
      status = HotelStatus.ready;
    } on Object catch (caught) {
      error = caught;
      status = HotelStatus.failed;
    }
    _notify();
  }

  Future<List<HotelGuest>> searchGuests(String query) => query.trim().length < 2
      ? Future.value(const [])
      : repository.searchGuests(query.trim());

  Future<HotelReservationDetail> loadReservationDetail(String reservation) =>
      repository.loadReservationDetail(reservation);

  Future<HotelBookingReceipt?> createBooking(
    HotelBookingRequest request,
  ) async {
    final selected = property;
    if (selected == null || isActing) return null;
    status = HotelStatus.acting;
    error = null;
    _notify();
    final HotelBookingReceipt receipt;
    try {
      receipt = await repository.createBooking(selected.name, request);
    } on Object catch (caught) {
      error = caught;
      status = HotelStatus.ready;
      _notify();
      return null;
    }
    await _refreshAfterWrite();
    return receipt;
  }

  Future<bool> checkIn(String reservation) =>
      _perform(() => repository.checkIn(reservation));

  Future<bool> checkOut(String reservation) =>
      _perform(() => repository.checkOut(reservation));

  Future<bool> updateHousekeeping(String room, String value) =>
      _perform(() => repository.updateHousekeeping(room, value));

  Future<bool> _perform(Future<void> Function() operation) async {
    if (isActing) return false;
    status = HotelStatus.acting;
    error = null;
    _notify();
    try {
      await operation();
    } on Object catch (caught) {
      error = caught;
      status = HotelStatus.ready;
      _notify();
      return false;
    }
    await _refreshAfterWrite();
    return true;
  }

  Future<void> _refreshAfterWrite() async {
    // 原订单已经成功时保留回执。刷新失败只改变页面状态。
    try {
      await _loadPropertyData();
      status = HotelStatus.ready;
    } on Object catch (caught) {
      error = caught;
      status = HotelStatus.failed;
    }
    _notify();
  }

  Future<void> _loadPropertyData() async {
    final selected = property!;
    final latest = await repository.loadSnapshot(selected.name);
    final calendar = await repository.loadAvailability(
      selected.name,
      startDate: _date(DateTime.now()),
    );
    final options = await repository.loadBookingOptions(selected.name);
    snapshot = latest;
    availability = calendar;
    bookingOptions = options;
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  static String _date(DateTime value) =>
      '${value.year.toString().padLeft(4, '0')}-'
      '${value.month.toString().padLeft(2, '0')}-'
      '${value.day.toString().padLeft(2, '0')}';
}
