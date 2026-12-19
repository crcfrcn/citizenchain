// 读取原版活动、验票名单和名单内持票人。
typedef TicketJson = Map<String, Object?>;

TicketJson ticketObject(Object? value) =>
    value is Map<String, Object?> ? value : const {};

final class TicketEvent {
  const TicketEvent(this.id, this.title);
  factory TicketEvent.fromJson(TicketJson value) =>
      TicketEvent(value['id'].toString(), value['title'] as String);
  final String id;
  final String title;
}

final class TicketList {
  const TicketList(this.id, this.name, this.total, this.checked);
  factory TicketList.fromJson(TicketJson value) => TicketList(
    value['id'].toString(),
    value['name'] as String,
    (value['total_attendees'] as num?)?.toInt() ?? 0,
    (value['checked_in_attendees'] as num?)?.toInt() ?? 0,
  );
  final String id;
  final String name;
  final int total;
  final int checked;
}

final class TicketAttendee {
  const TicketAttendee(this.id, this.name, this.status, this.checked);
  factory TicketAttendee.fromJson(TicketJson value) {
    final name = [
      value['first_name'],
      value['last_name'],
    ].whereType<String>().where((part) => part.isNotEmpty).join(' ');
    return TicketAttendee(
      value['public_id'] as String,
      name,
      value['status'] as String,
      value['check_in'] is Map,
    );
  }
  final String id;
  final String name;
  final String status;
  final bool checked;
  bool get active => status == 'ACTIVE';
}

final class TicketPageData<T> {
  const TicketPageData(this.items, this.page, this.lastPage);
  final List<T> items;
  final int page;
  final int lastPage;
}

bool ticketCode(String value) =>
    RegExp(r'^[A-Za-z0-9_-]{1,140}$').hasMatch(value);
