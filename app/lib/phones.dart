part of 'client.dart';

/// Only the owner session on the computer can use these two operations.
const getPhones = {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'GetPhones',
};

enum PhoneControl { openCode, closeCode, confirm, decline, disconnect }

Map<String, Object?> controlPhones({
  required String authorityGeneration,
  required PhoneControl control,
  String? askingId,
  String? phoneId,
}) {
  final valid = switch (control) {
    PhoneControl.openCode ||
    PhoneControl.closeCode => askingId == null && phoneId == null,
    PhoneControl.confirm ||
    PhoneControl.decline => _phoneId(askingId) && phoneId == null,
    PhoneControl.disconnect => _phoneId(phoneId) && askingId == null,
  };
  if (!valid || !_phoneId(authorityGeneration)) {
    throw ArgumentError('A phone command must identify its exact target.');
  }
  return {
    'protocol': {'major': 1, 'minor': 0},
    'operation': 'ControlPhones',
    'authorityGeneration': authorityGeneration,
    'control': switch (control) {
      PhoneControl.openCode => 'open_code',
      PhoneControl.closeCode => 'close_code',
      _ => control.name,
    },
    'askingId': ?askingId,
    'phoneId': ?phoneId,
  };
}

typedef PhoneCode = ({String ticket, int expires});
typedef PhoneAsking = ({
  String askingId,
  String name,
  String number,
  int expires,
});
typedef ConnectedPhone = ({
  String phoneId,
  String name,
  int since,
  bool connected,
});
typedef RemovedPhone = ({String phoneId, String name});

class PhonesReply extends HostReply {
  const PhonesReply(this.code, this.asking, this.devices, this.gone);
  final PhoneCode? code;
  final PhoneAsking? asking;
  final List<ConnectedPhone> devices;
  final List<RemovedPhone> gone;

  @override
  bool get operationEnabled => true;
}

bool _phoneId(Object? id) =>
    id is String && RegExp(r'^[!-~]{1,128}$').hasMatch(id);

/// A name is shown beside the digits on the computer. It must not inject
/// another line or change the reading direction of the confirmation.
bool validPhoneName(String value) =>
    value.trim() == value &&
    utf8.encode(value).length <= 120 &&
    RegExp(r"^[\p{L}\p{N} ._'\-()]+$", unicode: true).hasMatch(value);

PhonesReply _phones(Map phones) {
  String id(Object? value) {
    if (!_phoneId(value)) throw const FormatException();
    return value as String;
  }

  int time(Object? value) {
    if (value is! int || value < 0) throw const FormatException();
    return value;
  }

  String nameOf(Object? value) {
    if (value is! String || !validPhoneName(value)) {
      throw const FormatException();
    }
    return value;
  }

  PhoneCode? code;
  PhoneAsking? asking;
  if (phones.containsKey('code')) {
    final open = _as<Map>(phones['code']);
    final ticket = _as<String>(open['ticket']);
    if (ticket.isEmpty) throw const FormatException();
    code = (ticket: ticket, expires: time(open['expires']));
  }
  if (phones.containsKey('asking')) {
    final waiting = _as<Map>(phones['asking']);
    final number = _as<String>(waiting['number']);
    if (code != null || !RegExp(r'^[0-9]{4}$').hasMatch(number)) {
      throw const FormatException();
    }
    asking = (
      askingId: id(waiting['askingId']),
      name: nameOf(waiting['name']),
      number: number,
      expires: time(waiting['expires']),
    );
  }
  final devices = <ConnectedPhone>[];
  final gone = <RemovedPhone>[];
  final seen = <String>{};
  for (final key in ['devices', 'gone']) {
    for (final value in _as<List>(phones[key])) {
      final device = _as<Map>(value);
      final phoneId = id(device['phoneId']);
      final name = nameOf(device['name']);
      if (!seen.add(phoneId)) throw const FormatException();
      if (key == 'gone') {
        gone.add((phoneId: phoneId, name: name));
      } else {
        devices.add((
          phoneId: phoneId,
          name: name,
          since: time(device['since']),
          connected: _as<bool>(device['connected']),
        ));
      }
    }
  }
  return PhonesReply(code, asking, devices, gone);
}
