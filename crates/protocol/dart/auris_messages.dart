// Made by auris-schema from the schema auris 1.0. Change that file, not this one.

import 'dart:convert' as $convert;

import 'auris_protocol.dart';

/// The major and the minor version of the schema.
const aurisVersion = [1, 0];

/// A newer device may send a value that is not known here.
class Role {
  const Role(this.value);

  static const none = Role(0);
  static const user = Role(1);
  static const owner = Role(2);

  static const values = [none, user, owner];

  final int value;

  bool get known => values.contains(this);

  @override
  bool operator ==(Object other) => other is Role && other.value == value;

  @override
  int get hashCode => value;

  @override
  String toString() => switch (value) {
        0 => 'none',
        1 => 'user',
        2 => 'owner',
        _ => 'unknown value $value',
      };
}

/// A newer device may send a value that is not known here.
class Reason {
  const Reason(this.value);

  static const unknown = Reason(1);
  static const malformed = Reason(2);
  static const tooLarge = Reason(3);
  static const version = Reason(4);
  static const notProved = Reason(5);
  static const notAllowed = Reason(6);
  static const closed = Reason(7);
  static const blocked = Reason(8);
  static const busy = Reason(9);
  static const outOfRange = Reason(10);
  static const needsLease = Reason(11);
  static const leaseTaken = Reason(12);
  static const notNow = Reason(13);
  static const failed = Reason(14);
  static const ownersPlace = Reason(15);

  static const values = [unknown, malformed, tooLarge, version, notProved, notAllowed, closed, blocked, busy, outOfRange, needsLease, leaseTaken, notNow, failed, ownersPlace];

  final int value;

  bool get known => values.contains(this);

  @override
  bool operator ==(Object other) => other is Reason && other.value == value;

  @override
  int get hashCode => value;

  @override
  String toString() => switch (value) {
        1 => 'unknown',
        2 => 'malformed',
        3 => 'tooLarge',
        4 => 'version',
        5 => 'notProved',
        6 => 'notAllowed',
        7 => 'closed',
        8 => 'blocked',
        9 => 'busy',
        10 => 'outOfRange',
        11 => 'needsLease',
        12 => 'leaseTaken',
        13 => 'notNow',
        14 => 'failed',
        15 => 'ownersPlace',
        _ => 'unknown value $value',
      };
}

class Hello extends Message {
  const Hello({required this.protocol, required this.schema, required this.largest});

  factory Hello.read(Reader $from) {
    final protocol = [for (var $at = 0; $at < 2; $at += 1) $from.u8()];
    final schema = [for (var $at = 0; $at < 2; $at += 1) $from.u8()];
    final largest = $from.u16();
    final $message = Hello(protocol: protocol, schema: schema, largest: largest);
    $message.check();
    return $message;
  }

  final List<int> protocol;

  final List<int> schema;

  /// In bytes. At least 128.
  final int largest;

  static const groupId = 0;
  static const kindId = 1;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => Welcome.kindId;

  @override
  bool get isKept => protocol.length == 2 && schema.length == 2 && largest >= 128;

  @override
  void writeTo(Writer $to) {
    for (final $item in protocol) {
      $to.u8($item);
    }
    for (final $item in schema) {
      $to.u8($item);
    }
    $to.u16(largest);
  }
}

class Welcome extends Message {
  const Welcome({required this.protocol, required this.schema, required this.largest, required this.remembered});

  factory Welcome.read(Reader $from) {
    final protocol = [for (var $at = 0; $at < 2; $at += 1) $from.u8()];
    final schema = [for (var $at = 0; $at < 2; $at += 1) $from.u8()];
    final largest = $from.u16();
    final remembered = Role($from.u8());
    final $message = Welcome(protocol: protocol, schema: schema, largest: largest, remembered: remembered);
    $message.check();
    return $message;
  }

  final List<int> protocol;

  final List<int> schema;

  /// In bytes.
  final int largest;

  final Role remembered;

  static const groupId = 0;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  bool get isKept => protocol.length == 2 && schema.length == 2;

  @override
  void writeTo(Writer $to) {
    for (final $item in protocol) {
      $to.u8($item);
    }
    for (final $item in schema) {
      $to.u8($item);
    }
    $to.u16(largest);
    $to.u8(remembered.value);
  }
}

class Refused extends Message {
  const Refused({required this.reason, required this.wait});

  factory Refused.read(Reader $from) {
    final reason = $from.u8();
    final wait = $from.u32();
    final $message = Refused(reason: reason, wait: wait);
    $message.check();
    return $message;
  }

  final int reason;

  /// In ms.
  final int wait;

  static const groupId = 0;
  static const kindId = 255;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u8(reason);
    $to.u32(wait);
  }
}

class Prove extends Message {
  const Prove({required this.proof});

  factory Prove.read(Reader $from) {
    final proof = $from.bytes();
    final $message = Prove(proof: proof);
    $message.check();
    return $message;
  }

  /// At most 256 bytes.
  final List<int> proof;

  static const groupId = 1;
  static const kindId = 1;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => Proved.kindId;

  @override
  bool get isKept => proof.length <= 256;

  @override
  void writeTo(Writer $to) {
    $to.bytes(proof);
  }
}

class Continue extends Message {
  const Continue({required this.proof});

  factory Continue.read(Reader $from) {
    final proof = $from.bytes();
    final $message = Continue(proof: proof);
    $message.check();
    return $message;
  }

  /// At most 256 bytes.
  final List<int> proof;

  static const groupId = 1;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  bool get isKept => proof.length <= 256;

  @override
  void writeTo(Writer $to) {
    $to.bytes(proof);
  }
}

class Proved extends Message {
  const Proved({required this.role});

  factory Proved.read(Reader $from) {
    final role = Role($from.u8());
    final $message = Proved(role: role);
    $message.check();
    return $message;
  }

  final Role role;

  static const groupId = 1;
  static const kindId = 130;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u8(role.value);
  }
}

class GetDevice extends Message {
  const GetDevice();

  factory GetDevice.read(Reader $from) {
    final $message = const GetDevice();
    $message.check();
    return $message;
  }

  static const groupId = 1;
  static const kindId = 2;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => Device.kindId;

  @override
  void writeTo(Writer $to) {}
}

class Device extends Message {
  const Device({required this.id, required this.product, required this.name, required this.firmware});

  factory Device.read(Reader $from) {
    final id = [for (var $at = 0; $at < 16; $at += 1) $from.u8()];
    final product = $from.text();
    final name = $from.text();
    final firmware = [for (var $at = 0; $at < 3; $at += 1) $from.u16()];
    final $message = Device(id: id, product: product, name: name, firmware: firmware);
    $message.check();
    return $message;
  }

  final List<int> id;

  /// At most 32 bytes.
  final String product;

  /// At most 32 bytes.
  final String name;

  final List<int> firmware;

  static const groupId = 1;
  static const kindId = 131;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  bool get isKept => id.length == 16 && $convert.utf8.encode(product).length <= 32 && $convert.utf8.encode(name).length <= 32 && firmware.length == 3;

  @override
  void writeTo(Writer $to) {
    for (final $item in id) {
      $to.u8($item);
    }
    $to.text(product);
    $to.text(name);
    for (final $item in firmware) {
      $to.u16($item);
    }
  }
}

class SetName extends Message {
  const SetName({required this.name});

  factory SetName.read(Reader $from) {
    final name = $from.text();
    final $message = SetName(name: name);
    $message.check();
    return $message;
  }

  /// At most 32 bytes.
  final String name;

  static const groupId = 1;
  static const kindId = 3;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => Done.kindId;

  @override
  bool get mayRepeat => true;

  @override
  bool get isKept => $convert.utf8.encode(name).length <= 32;

  @override
  void writeTo(Writer $to) {
    $to.text(name);
  }
}

class ForgetOthers extends Message {
  const ForgetOthers();

  factory ForgetOthers.read(Reader $from) {
    final $message = const ForgetOthers();
    $message.check();
    return $message;
  }

  static const groupId = 1;
  static const kindId = 4;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => Done.kindId;

  @override
  bool get mayRepeat => true;

  @override
  void writeTo(Writer $to) {}
}

class Done extends Message {
  const Done();

  factory Done.read(Reader $from) {
    final $message = const Done();
    $message.check();
    return $message;
  }

  static const groupId = 1;
  static const kindId = 132;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {}
}

class Sync extends Message {
  const Sync({required this.start, required this.revision});

  factory Sync.read(Reader $from) {
    final start = $from.u32();
    final revision = $from.u32();
    final $message = Sync(start: start, revision: revision);
    $message.check();
    return $message;
  }

  final int start;

  final int revision;

  static const groupId = 2;
  static const kindId = 1;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => Synced.kindId;

  @override
  bool get mayRepeat => true;

  @override
  void writeTo(Writer $to) {
    $to.u32(start);
    $to.u32(revision);
  }
}

class Synced extends Message {
  const Synced({required this.start, required this.revision});

  factory Synced.read(Reader $from) {
    final start = $from.u32();
    final revision = $from.u32();
    final $message = Synced(start: start, revision: revision);
    $message.check();
    return $message;
  }

  final int start;

  final int revision;

  static const groupId = 2;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u32(start);
    $to.u32(revision);
  }
}

class Take extends Message {
  const Take({required this.scope, required this.time});

  factory Take.read(Reader $from) {
    final scope = $from.u8();
    final time = $from.u16();
    final $message = Take(scope: scope, time: time);
    $message.check();
    return $message;
  }

  final int scope;

  /// In ms.
  final int time;

  static const groupId = 3;
  static const kindId = 1;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => Given.kindId;

  @override
  bool get mayRepeat => true;

  @override
  void writeTo(Writer $to) {
    $to.u8(scope);
    $to.u16(time);
  }
}

class Release extends Message {
  const Release({required this.scope});

  factory Release.read(Reader $from) {
    final scope = $from.u8();
    final $message = Release(scope: scope);
    $message.check();
    return $message;
  }

  final int scope;

  static const groupId = 3;
  static const kindId = 2;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  int get messageReply => Released.kindId;

  @override
  bool get mayRepeat => true;

  @override
  void writeTo(Writer $to) {
    $to.u8(scope);
  }
}

class Given extends Message {
  const Given({required this.scope, required this.time});

  factory Given.read(Reader $from) {
    final scope = $from.u8();
    final time = $from.u16();
    final $message = Given(scope: scope, time: time);
    $message.check();
    return $message;
  }

  final int scope;

  /// In ms.
  final int time;

  static const groupId = 3;
  static const kindId = 129;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u8(scope);
    $to.u16(time);
  }
}

class Released extends Message {
  const Released({required this.scope});

  factory Released.read(Reader $from) {
    final scope = $from.u8();
    final $message = Released(scope: scope);
    $message.check();
    return $message;
  }

  final int scope;

  static const groupId = 3;
  static const kindId = 130;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u8(scope);
  }
}

class Ended extends Message {
  const Ended({required this.scope});

  factory Ended.read(Reader $from) {
    final scope = $from.u8();
    final $message = Ended(scope: scope);
    $message.check();
    return $message;
  }

  final int scope;

  static const groupId = 3;
  static const kindId = 131;

  @override
  int get messageGroup => groupId;

  @override
  int get messageKind => kindId;

  @override
  void writeTo(Writer $to) {
    $to.u8(scope);
  }
}

/// One function for each request. It ends with the reply, or throws [RequestRefused] or [NoAnswer].
class AurisRequests {
  const AurisRequests(this._client);

  final Client _client;

  /// Needs the role `user`. Never send it again without looking at the state first.
  Future<Device> getDevice() async =>
      Device.read(await _client.request(const GetDevice()));

  /// Needs the role `owner`. Doing it twice is the same as once.
  Future<Done> setName({required String name}) async =>
      Done.read(await _client.request(SetName(name: name)));

  /// Needs the role `owner`. Doing it twice is the same as once.
  Future<Done> forgetOthers() async =>
      Done.read(await _client.request(const ForgetOthers()));

  /// Needs the role `user`. Doing it twice is the same as once.
  Future<Synced> sync({required int start, required int revision}) async =>
      Synced.read(await _client.request(Sync(start: start, revision: revision)));

  /// Needs the role `user`. Doing it twice is the same as once.
  Future<Given> take({required int scope, required int time}) async =>
      Given.read(await _client.request(Take(scope: scope, time: time)));

  /// Needs the role `user`. Doing it twice is the same as once.
  Future<Released> release({required int scope}) async =>
      Released.read(await _client.request(Release(scope: scope)));
}

/// A message of the device, or null if it is from a newer version and not known here.
Message? readAurisMessage(Header header, Reader fields) =>
    switch ((header.group, header.kind)) {
      (Welcome.groupId, Welcome.kindId) => Welcome.read(fields),
      (Refused.groupId, Refused.kindId) => Refused.read(fields),
      (Continue.groupId, Continue.kindId) => Continue.read(fields),
      (Proved.groupId, Proved.kindId) => Proved.read(fields),
      (Device.groupId, Device.kindId) => Device.read(fields),
      (Done.groupId, Done.kindId) => Done.read(fields),
      (Synced.groupId, Synced.kindId) => Synced.read(fields),
      (Given.groupId, Given.kindId) => Given.read(fields),
      (Released.groupId, Released.kindId) => Released.read(fields),
      (Ended.groupId, Ended.kindId) => Ended.read(fields),
      _ => null,
    };
