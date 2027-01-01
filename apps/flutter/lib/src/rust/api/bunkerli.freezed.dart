// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'bunkerli.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$AccountUsageInfo {

 PlatformInt64 get storageUsed; PlatformInt64 get storageLimit; PlatformInt64 get trafficUsed; PlatformInt64 get trafficLimit; PlatformInt64? get recoveryCreatedAt;
/// Create a copy of AccountUsageInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$AccountUsageInfoCopyWith<AccountUsageInfo> get copyWith => _$AccountUsageInfoCopyWithImpl<AccountUsageInfo>(this as AccountUsageInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as AccountUsageInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is AccountUsageInfo&&(identical(other.storageUsed, _this.storageUsed) || other.storageUsed == _this.storageUsed)&&(identical(other.storageLimit, _this.storageLimit) || other.storageLimit == _this.storageLimit)&&(identical(other.trafficUsed, _this.trafficUsed) || other.trafficUsed == _this.trafficUsed)&&(identical(other.trafficLimit, _this.trafficLimit) || other.trafficLimit == _this.trafficLimit)&&(identical(other.recoveryCreatedAt, _this.recoveryCreatedAt) || other.recoveryCreatedAt == _this.recoveryCreatedAt));
}


@override
int get hashCode {
  final _this = this as AccountUsageInfo;
  return Object.hash(runtimeType,_this.storageUsed,_this.storageLimit,_this.trafficUsed,_this.trafficLimit,_this.recoveryCreatedAt);
}

@override
String toString() {
  final _this = this as AccountUsageInfo;
  return 'AccountUsageInfo(storageUsed: ${_this.storageUsed}, storageLimit: ${_this.storageLimit}, trafficUsed: ${_this.trafficUsed}, trafficLimit: ${_this.trafficLimit}, recoveryCreatedAt: ${_this.recoveryCreatedAt})';
}


}

/// @nodoc
abstract mixin class $AccountUsageInfoCopyWith<$Res>  {
  factory $AccountUsageInfoCopyWith(AccountUsageInfo value, $Res Function(AccountUsageInfo) _then) = _$AccountUsageInfoCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 storageUsed, PlatformInt64 storageLimit, PlatformInt64 trafficUsed, PlatformInt64 trafficLimit, PlatformInt64? recoveryCreatedAt
});




}
/// @nodoc
class _$AccountUsageInfoCopyWithImpl<$Res>
    implements $AccountUsageInfoCopyWith<$Res> {
  _$AccountUsageInfoCopyWithImpl(this._self, this._then);

  final AccountUsageInfo _self;
  final $Res Function(AccountUsageInfo) _then;

/// Create a copy of AccountUsageInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? storageUsed = null,Object? storageLimit = null,Object? trafficUsed = null,Object? trafficLimit = null,Object? recoveryCreatedAt = freezed,}) {
  return _then(AccountUsageInfo(
storageUsed: null == storageUsed ? _self.storageUsed : storageUsed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,storageLimit: null == storageLimit ? _self.storageLimit : storageLimit // ignore: cast_nullable_to_non_nullable
as PlatformInt64,trafficUsed: null == trafficUsed ? _self.trafficUsed : trafficUsed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,trafficLimit: null == trafficLimit ? _self.trafficLimit : trafficLimit // ignore: cast_nullable_to_non_nullable
as PlatformInt64,recoveryCreatedAt: freezed == recoveryCreatedAt ? _self.recoveryCreatedAt : recoveryCreatedAt // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}

}


/// Adds pattern-matching-related methods to [AccountUsageInfo].
extension AccountUsageInfoPatterns on AccountUsageInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _AccountUsageInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _AccountUsageInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _AccountUsageInfo value)  $default,){
final _that = this;
switch (_that) {
case _AccountUsageInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _AccountUsageInfo value)?  $default,){
final _that = this;
switch (_that) {
case _AccountUsageInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 storageUsed,  PlatformInt64 storageLimit,  PlatformInt64 trafficUsed,  PlatformInt64 trafficLimit,  PlatformInt64? recoveryCreatedAt)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _AccountUsageInfo() when $default != null:
return $default(_that.storageUsed,_that.storageLimit,_that.trafficUsed,_that.trafficLimit,_that.recoveryCreatedAt);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 storageUsed,  PlatformInt64 storageLimit,  PlatformInt64 trafficUsed,  PlatformInt64 trafficLimit,  PlatformInt64? recoveryCreatedAt)  $default,) {final _that = this;
switch (_that) {
case _AccountUsageInfo():
return $default(_that.storageUsed,_that.storageLimit,_that.trafficUsed,_that.trafficLimit,_that.recoveryCreatedAt);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 storageUsed,  PlatformInt64 storageLimit,  PlatformInt64 trafficUsed,  PlatformInt64 trafficLimit,  PlatformInt64? recoveryCreatedAt)?  $default,) {final _that = this;
switch (_that) {
case _AccountUsageInfo() when $default != null:
return $default(_that.storageUsed,_that.storageLimit,_that.trafficUsed,_that.trafficLimit,_that.recoveryCreatedAt);case _:
  return null;

}
}

}

/// @nodoc


class _AccountUsageInfo implements AccountUsageInfo {
  const _AccountUsageInfo({required this.storageUsed, required this.storageLimit, required this.trafficUsed, required this.trafficLimit, this.recoveryCreatedAt});
  

@override final  PlatformInt64 storageUsed;
@override final  PlatformInt64 storageLimit;
@override final  PlatformInt64 trafficUsed;
@override final  PlatformInt64 trafficLimit;
@override final  PlatformInt64? recoveryCreatedAt;

/// Create a copy of AccountUsageInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$AccountUsageInfoCopyWith<_AccountUsageInfo> get copyWith => __$AccountUsageInfoCopyWithImpl<_AccountUsageInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _AccountUsageInfo&&(identical(other.storageUsed, storageUsed) || other.storageUsed == storageUsed)&&(identical(other.storageLimit, storageLimit) || other.storageLimit == storageLimit)&&(identical(other.trafficUsed, trafficUsed) || other.trafficUsed == trafficUsed)&&(identical(other.trafficLimit, trafficLimit) || other.trafficLimit == trafficLimit)&&(identical(other.recoveryCreatedAt, recoveryCreatedAt) || other.recoveryCreatedAt == recoveryCreatedAt));
}


@override
int get hashCode {
    return Object.hash(runtimeType,storageUsed,storageLimit,trafficUsed,trafficLimit,recoveryCreatedAt);
}

@override
String toString() {
    return 'AccountUsageInfo(storageUsed: $storageUsed, storageLimit: $storageLimit, trafficUsed: $trafficUsed, trafficLimit: $trafficLimit, recoveryCreatedAt: $recoveryCreatedAt)';
}


}

/// @nodoc
abstract mixin class _$AccountUsageInfoCopyWith<$Res> implements $AccountUsageInfoCopyWith<$Res> {
  factory _$AccountUsageInfoCopyWith(_AccountUsageInfo value, $Res Function(_AccountUsageInfo) _then) = __$AccountUsageInfoCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 storageUsed, PlatformInt64 storageLimit, PlatformInt64 trafficUsed, PlatformInt64 trafficLimit, PlatformInt64? recoveryCreatedAt
});




}
/// @nodoc
class __$AccountUsageInfoCopyWithImpl<$Res>
    implements _$AccountUsageInfoCopyWith<$Res> {
  __$AccountUsageInfoCopyWithImpl(this._self, this._then);

  final _AccountUsageInfo _self;
  final $Res Function(_AccountUsageInfo) _then;

/// Create a copy of AccountUsageInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? storageUsed = null,Object? storageLimit = null,Object? trafficUsed = null,Object? trafficLimit = null,Object? recoveryCreatedAt = freezed,}) {
  return _then(_AccountUsageInfo(
storageUsed: null == storageUsed ? _self.storageUsed : storageUsed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,storageLimit: null == storageLimit ? _self.storageLimit : storageLimit // ignore: cast_nullable_to_non_nullable
as PlatformInt64,trafficUsed: null == trafficUsed ? _self.trafficUsed : trafficUsed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,trafficLimit: null == trafficLimit ? _self.trafficLimit : trafficLimit // ignore: cast_nullable_to_non_nullable
as PlatformInt64,recoveryCreatedAt: freezed == recoveryCreatedAt ? _self.recoveryCreatedAt : recoveryCreatedAt // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}


}

/// @nodoc
mixin _$ActivityInfo {

 String get id; String get kind; String get description; String get state; String? get waitingFor; String? get error; PlatformInt64? get progressDone; PlatformInt64? get progressTotal; String? get progressUnit; bool get canRunNow; bool get canStop;
/// Create a copy of ActivityInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ActivityInfoCopyWith<ActivityInfo> get copyWith => _$ActivityInfoCopyWithImpl<ActivityInfo>(this as ActivityInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ActivityInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ActivityInfo&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.kind, _this.kind) || other.kind == _this.kind)&&(identical(other.description, _this.description) || other.description == _this.description)&&(identical(other.state, _this.state) || other.state == _this.state)&&(identical(other.waitingFor, _this.waitingFor) || other.waitingFor == _this.waitingFor)&&(identical(other.error, _this.error) || other.error == _this.error)&&(identical(other.progressDone, _this.progressDone) || other.progressDone == _this.progressDone)&&(identical(other.progressTotal, _this.progressTotal) || other.progressTotal == _this.progressTotal)&&(identical(other.progressUnit, _this.progressUnit) || other.progressUnit == _this.progressUnit)&&(identical(other.canRunNow, _this.canRunNow) || other.canRunNow == _this.canRunNow)&&(identical(other.canStop, _this.canStop) || other.canStop == _this.canStop));
}


@override
int get hashCode {
  final _this = this as ActivityInfo;
  return Object.hash(runtimeType,_this.id,_this.kind,_this.description,_this.state,_this.waitingFor,_this.error,_this.progressDone,_this.progressTotal,_this.progressUnit,_this.canRunNow,_this.canStop);
}

@override
String toString() {
  final _this = this as ActivityInfo;
  return 'ActivityInfo(id: ${_this.id}, kind: ${_this.kind}, description: ${_this.description}, state: ${_this.state}, waitingFor: ${_this.waitingFor}, error: ${_this.error}, progressDone: ${_this.progressDone}, progressTotal: ${_this.progressTotal}, progressUnit: ${_this.progressUnit}, canRunNow: ${_this.canRunNow}, canStop: ${_this.canStop})';
}


}

/// @nodoc
abstract mixin class $ActivityInfoCopyWith<$Res>  {
  factory $ActivityInfoCopyWith(ActivityInfo value, $Res Function(ActivityInfo) _then) = _$ActivityInfoCopyWithImpl;
@useResult
$Res call({
 String id, String kind, String description, String state, String? waitingFor, String? error, PlatformInt64? progressDone, PlatformInt64? progressTotal, String? progressUnit, bool canRunNow, bool canStop
});




}
/// @nodoc
class _$ActivityInfoCopyWithImpl<$Res>
    implements $ActivityInfoCopyWith<$Res> {
  _$ActivityInfoCopyWithImpl(this._self, this._then);

  final ActivityInfo _self;
  final $Res Function(ActivityInfo) _then;

/// Create a copy of ActivityInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? id = null,Object? kind = null,Object? description = null,Object? state = null,Object? waitingFor = freezed,Object? error = freezed,Object? progressDone = freezed,Object? progressTotal = freezed,Object? progressUnit = freezed,Object? canRunNow = null,Object? canStop = null,}) {
  return _then(ActivityInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,description: null == description ? _self.description : description // ignore: cast_nullable_to_non_nullable
as String,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as String,waitingFor: freezed == waitingFor ? _self.waitingFor : waitingFor // ignore: cast_nullable_to_non_nullable
as String?,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,progressDone: freezed == progressDone ? _self.progressDone : progressDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressTotal: freezed == progressTotal ? _self.progressTotal : progressTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressUnit: freezed == progressUnit ? _self.progressUnit : progressUnit // ignore: cast_nullable_to_non_nullable
as String?,canRunNow: null == canRunNow ? _self.canRunNow : canRunNow // ignore: cast_nullable_to_non_nullable
as bool,canStop: null == canStop ? _self.canStop : canStop // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [ActivityInfo].
extension ActivityInfoPatterns on ActivityInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ActivityInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ActivityInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ActivityInfo value)  $default,){
final _that = this;
switch (_that) {
case _ActivityInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ActivityInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ActivityInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String id,  String kind,  String description,  String state,  String? waitingFor,  String? error,  PlatformInt64? progressDone,  PlatformInt64? progressTotal,  String? progressUnit,  bool canRunNow,  bool canStop)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ActivityInfo() when $default != null:
return $default(_that.id,_that.kind,_that.description,_that.state,_that.waitingFor,_that.error,_that.progressDone,_that.progressTotal,_that.progressUnit,_that.canRunNow,_that.canStop);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String id,  String kind,  String description,  String state,  String? waitingFor,  String? error,  PlatformInt64? progressDone,  PlatformInt64? progressTotal,  String? progressUnit,  bool canRunNow,  bool canStop)  $default,) {final _that = this;
switch (_that) {
case _ActivityInfo():
return $default(_that.id,_that.kind,_that.description,_that.state,_that.waitingFor,_that.error,_that.progressDone,_that.progressTotal,_that.progressUnit,_that.canRunNow,_that.canStop);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String id,  String kind,  String description,  String state,  String? waitingFor,  String? error,  PlatformInt64? progressDone,  PlatformInt64? progressTotal,  String? progressUnit,  bool canRunNow,  bool canStop)?  $default,) {final _that = this;
switch (_that) {
case _ActivityInfo() when $default != null:
return $default(_that.id,_that.kind,_that.description,_that.state,_that.waitingFor,_that.error,_that.progressDone,_that.progressTotal,_that.progressUnit,_that.canRunNow,_that.canStop);case _:
  return null;

}
}

}

/// @nodoc


class _ActivityInfo implements ActivityInfo {
  const _ActivityInfo({required this.id, required this.kind, required this.description, required this.state, this.waitingFor, this.error, this.progressDone, this.progressTotal, this.progressUnit, required this.canRunNow, required this.canStop});
  

@override final  String id;
@override final  String kind;
@override final  String description;
@override final  String state;
@override final  String? waitingFor;
@override final  String? error;
@override final  PlatformInt64? progressDone;
@override final  PlatformInt64? progressTotal;
@override final  String? progressUnit;
@override final  bool canRunNow;
@override final  bool canStop;

/// Create a copy of ActivityInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ActivityInfoCopyWith<_ActivityInfo> get copyWith => __$ActivityInfoCopyWithImpl<_ActivityInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ActivityInfo&&(identical(other.id, id) || other.id == id)&&(identical(other.kind, kind) || other.kind == kind)&&(identical(other.description, description) || other.description == description)&&(identical(other.state, state) || other.state == state)&&(identical(other.waitingFor, waitingFor) || other.waitingFor == waitingFor)&&(identical(other.error, error) || other.error == error)&&(identical(other.progressDone, progressDone) || other.progressDone == progressDone)&&(identical(other.progressTotal, progressTotal) || other.progressTotal == progressTotal)&&(identical(other.progressUnit, progressUnit) || other.progressUnit == progressUnit)&&(identical(other.canRunNow, canRunNow) || other.canRunNow == canRunNow)&&(identical(other.canStop, canStop) || other.canStop == canStop));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,kind,description,state,waitingFor,error,progressDone,progressTotal,progressUnit,canRunNow,canStop);
}

@override
String toString() {
    return 'ActivityInfo(id: $id, kind: $kind, description: $description, state: $state, waitingFor: $waitingFor, error: $error, progressDone: $progressDone, progressTotal: $progressTotal, progressUnit: $progressUnit, canRunNow: $canRunNow, canStop: $canStop)';
}


}

/// @nodoc
abstract mixin class _$ActivityInfoCopyWith<$Res> implements $ActivityInfoCopyWith<$Res> {
  factory _$ActivityInfoCopyWith(_ActivityInfo value, $Res Function(_ActivityInfo) _then) = __$ActivityInfoCopyWithImpl;
@override @useResult
$Res call({
 String id, String kind, String description, String state, String? waitingFor, String? error, PlatformInt64? progressDone, PlatformInt64? progressTotal, String? progressUnit, bool canRunNow, bool canStop
});




}
/// @nodoc
class __$ActivityInfoCopyWithImpl<$Res>
    implements _$ActivityInfoCopyWith<$Res> {
  __$ActivityInfoCopyWithImpl(this._self, this._then);

  final _ActivityInfo _self;
  final $Res Function(_ActivityInfo) _then;

/// Create a copy of ActivityInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? kind = null,Object? description = null,Object? state = null,Object? waitingFor = freezed,Object? error = freezed,Object? progressDone = freezed,Object? progressTotal = freezed,Object? progressUnit = freezed,Object? canRunNow = null,Object? canStop = null,}) {
  return _then(_ActivityInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,description: null == description ? _self.description : description // ignore: cast_nullable_to_non_nullable
as String,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as String,waitingFor: freezed == waitingFor ? _self.waitingFor : waitingFor // ignore: cast_nullable_to_non_nullable
as String?,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,progressDone: freezed == progressDone ? _self.progressDone : progressDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressTotal: freezed == progressTotal ? _self.progressTotal : progressTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressUnit: freezed == progressUnit ? _self.progressUnit : progressUnit // ignore: cast_nullable_to_non_nullable
as String?,canRunNow: null == canRunNow ? _self.canRunNow : canRunNow // ignore: cast_nullable_to_non_nullable
as bool,canStop: null == canStop ? _self.canStop : canStop // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$AlbumInfo {

 String get name; PlatformInt64? get count;
/// Create a copy of AlbumInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$AlbumInfoCopyWith<AlbumInfo> get copyWith => _$AlbumInfoCopyWithImpl<AlbumInfo>(this as AlbumInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as AlbumInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is AlbumInfo&&(identical(other.name, _this.name) || other.name == _this.name)&&(identical(other.count, _this.count) || other.count == _this.count));
}


@override
int get hashCode {
  final _this = this as AlbumInfo;
  return Object.hash(runtimeType,_this.name,_this.count);
}

@override
String toString() {
  final _this = this as AlbumInfo;
  return 'AlbumInfo(name: ${_this.name}, count: ${_this.count})';
}


}

/// @nodoc
abstract mixin class $AlbumInfoCopyWith<$Res>  {
  factory $AlbumInfoCopyWith(AlbumInfo value, $Res Function(AlbumInfo) _then) = _$AlbumInfoCopyWithImpl;
@useResult
$Res call({
 String name, PlatformInt64? count
});




}
/// @nodoc
class _$AlbumInfoCopyWithImpl<$Res>
    implements $AlbumInfoCopyWith<$Res> {
  _$AlbumInfoCopyWithImpl(this._self, this._then);

  final AlbumInfo _self;
  final $Res Function(AlbumInfo) _then;

/// Create a copy of AlbumInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? name = null,Object? count = freezed,}) {
  return _then(AlbumInfo(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,count: freezed == count ? _self.count : count // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}

}


/// Adds pattern-matching-related methods to [AlbumInfo].
extension AlbumInfoPatterns on AlbumInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _AlbumInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _AlbumInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _AlbumInfo value)  $default,){
final _that = this;
switch (_that) {
case _AlbumInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _AlbumInfo value)?  $default,){
final _that = this;
switch (_that) {
case _AlbumInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String name,  PlatformInt64? count)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _AlbumInfo() when $default != null:
return $default(_that.name,_that.count);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String name,  PlatformInt64? count)  $default,) {final _that = this;
switch (_that) {
case _AlbumInfo():
return $default(_that.name,_that.count);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String name,  PlatformInt64? count)?  $default,) {final _that = this;
switch (_that) {
case _AlbumInfo() when $default != null:
return $default(_that.name,_that.count);case _:
  return null;

}
}

}

/// @nodoc


class _AlbumInfo implements AlbumInfo {
  const _AlbumInfo({required this.name, this.count});
  

@override final  String name;
@override final  PlatformInt64? count;

/// Create a copy of AlbumInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$AlbumInfoCopyWith<_AlbumInfo> get copyWith => __$AlbumInfoCopyWithImpl<_AlbumInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _AlbumInfo&&(identical(other.name, name) || other.name == name)&&(identical(other.count, count) || other.count == count));
}


@override
int get hashCode {
    return Object.hash(runtimeType,name,count);
}

@override
String toString() {
    return 'AlbumInfo(name: $name, count: $count)';
}


}

/// @nodoc
abstract mixin class _$AlbumInfoCopyWith<$Res> implements $AlbumInfoCopyWith<$Res> {
  factory _$AlbumInfoCopyWith(_AlbumInfo value, $Res Function(_AlbumInfo) _then) = __$AlbumInfoCopyWithImpl;
@override @useResult
$Res call({
 String name, PlatformInt64? count
});




}
/// @nodoc
class __$AlbumInfoCopyWithImpl<$Res>
    implements _$AlbumInfoCopyWith<$Res> {
  __$AlbumInfoCopyWithImpl(this._self, this._then);

  final _AlbumInfo _self;
  final $Res Function(_AlbumInfo) _then;

/// Create a copy of AlbumInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? name = null,Object? count = freezed,}) {
  return _then(_AlbumInfo(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,count: freezed == count ? _self.count : count // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}


}

/// @nodoc
mixin _$AlbumOrderInfo {

 String get by; bool get ascending;
/// Create a copy of AlbumOrderInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$AlbumOrderInfoCopyWith<AlbumOrderInfo> get copyWith => _$AlbumOrderInfoCopyWithImpl<AlbumOrderInfo>(this as AlbumOrderInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as AlbumOrderInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is AlbumOrderInfo&&(identical(other.by, _this.by) || other.by == _this.by)&&(identical(other.ascending, _this.ascending) || other.ascending == _this.ascending));
}


@override
int get hashCode {
  final _this = this as AlbumOrderInfo;
  return Object.hash(runtimeType,_this.by,_this.ascending);
}

@override
String toString() {
  final _this = this as AlbumOrderInfo;
  return 'AlbumOrderInfo(by: ${_this.by}, ascending: ${_this.ascending})';
}


}

/// @nodoc
abstract mixin class $AlbumOrderInfoCopyWith<$Res>  {
  factory $AlbumOrderInfoCopyWith(AlbumOrderInfo value, $Res Function(AlbumOrderInfo) _then) = _$AlbumOrderInfoCopyWithImpl;
@useResult
$Res call({
 String by, bool ascending
});




}
/// @nodoc
class _$AlbumOrderInfoCopyWithImpl<$Res>
    implements $AlbumOrderInfoCopyWith<$Res> {
  _$AlbumOrderInfoCopyWithImpl(this._self, this._then);

  final AlbumOrderInfo _self;
  final $Res Function(AlbumOrderInfo) _then;

/// Create a copy of AlbumOrderInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? by = null,Object? ascending = null,}) {
  return _then(AlbumOrderInfo(
by: null == by ? _self.by : by // ignore: cast_nullable_to_non_nullable
as String,ascending: null == ascending ? _self.ascending : ascending // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [AlbumOrderInfo].
extension AlbumOrderInfoPatterns on AlbumOrderInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _AlbumOrderInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _AlbumOrderInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _AlbumOrderInfo value)  $default,){
final _that = this;
switch (_that) {
case _AlbumOrderInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _AlbumOrderInfo value)?  $default,){
final _that = this;
switch (_that) {
case _AlbumOrderInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String by,  bool ascending)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _AlbumOrderInfo() when $default != null:
return $default(_that.by,_that.ascending);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String by,  bool ascending)  $default,) {final _that = this;
switch (_that) {
case _AlbumOrderInfo():
return $default(_that.by,_that.ascending);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String by,  bool ascending)?  $default,) {final _that = this;
switch (_that) {
case _AlbumOrderInfo() when $default != null:
return $default(_that.by,_that.ascending);case _:
  return null;

}
}

}

/// @nodoc


class _AlbumOrderInfo implements AlbumOrderInfo {
  const _AlbumOrderInfo({required this.by, required this.ascending});
  

@override final  String by;
@override final  bool ascending;

/// Create a copy of AlbumOrderInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$AlbumOrderInfoCopyWith<_AlbumOrderInfo> get copyWith => __$AlbumOrderInfoCopyWithImpl<_AlbumOrderInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _AlbumOrderInfo&&(identical(other.by, by) || other.by == by)&&(identical(other.ascending, ascending) || other.ascending == ascending));
}


@override
int get hashCode {
    return Object.hash(runtimeType,by,ascending);
}

@override
String toString() {
    return 'AlbumOrderInfo(by: $by, ascending: $ascending)';
}


}

/// @nodoc
abstract mixin class _$AlbumOrderInfoCopyWith<$Res> implements $AlbumOrderInfoCopyWith<$Res> {
  factory _$AlbumOrderInfoCopyWith(_AlbumOrderInfo value, $Res Function(_AlbumOrderInfo) _then) = __$AlbumOrderInfoCopyWithImpl;
@override @useResult
$Res call({
 String by, bool ascending
});




}
/// @nodoc
class __$AlbumOrderInfoCopyWithImpl<$Res>
    implements _$AlbumOrderInfoCopyWith<$Res> {
  __$AlbumOrderInfoCopyWithImpl(this._self, this._then);

  final _AlbumOrderInfo _self;
  final $Res Function(_AlbumOrderInfo) _then;

/// Create a copy of AlbumOrderInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? by = null,Object? ascending = null,}) {
  return _then(_AlbumOrderInfo(
by: null == by ? _self.by : by // ignore: cast_nullable_to_non_nullable
as String,ascending: null == ascending ? _self.ascending : ascending // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$AlbumPreviewInfo {

 PlatformInt64 get count; List<PhotoInfo> get covers; PlatformInt64? get newestWallMs;
/// Create a copy of AlbumPreviewInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$AlbumPreviewInfoCopyWith<AlbumPreviewInfo> get copyWith => _$AlbumPreviewInfoCopyWithImpl<AlbumPreviewInfo>(this as AlbumPreviewInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as AlbumPreviewInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is AlbumPreviewInfo&&(identical(other.count, _this.count) || other.count == _this.count)&&const DeepCollectionEquality().equals(other.covers, _this.covers)&&(identical(other.newestWallMs, _this.newestWallMs) || other.newestWallMs == _this.newestWallMs));
}


@override
int get hashCode {
  final _this = this as AlbumPreviewInfo;
  return Object.hash(runtimeType,_this.count,const DeepCollectionEquality().hash(_this.covers),_this.newestWallMs);
}

@override
String toString() {
  final _this = this as AlbumPreviewInfo;
  return 'AlbumPreviewInfo(count: ${_this.count}, covers: ${_this.covers}, newestWallMs: ${_this.newestWallMs})';
}


}

/// @nodoc
abstract mixin class $AlbumPreviewInfoCopyWith<$Res>  {
  factory $AlbumPreviewInfoCopyWith(AlbumPreviewInfo value, $Res Function(AlbumPreviewInfo) _then) = _$AlbumPreviewInfoCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 count, List<PhotoInfo> covers, PlatformInt64? newestWallMs
});




}
/// @nodoc
class _$AlbumPreviewInfoCopyWithImpl<$Res>
    implements $AlbumPreviewInfoCopyWith<$Res> {
  _$AlbumPreviewInfoCopyWithImpl(this._self, this._then);

  final AlbumPreviewInfo _self;
  final $Res Function(AlbumPreviewInfo) _then;

/// Create a copy of AlbumPreviewInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? count = null,Object? covers = null,Object? newestWallMs = freezed,}) {
  return _then(AlbumPreviewInfo(
count: null == count ? _self.count : count // ignore: cast_nullable_to_non_nullable
as PlatformInt64,covers: null == covers ? _self.covers : covers // ignore: cast_nullable_to_non_nullable
as List<PhotoInfo>,newestWallMs: freezed == newestWallMs ? _self.newestWallMs : newestWallMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}

}


/// Adds pattern-matching-related methods to [AlbumPreviewInfo].
extension AlbumPreviewInfoPatterns on AlbumPreviewInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _AlbumPreviewInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _AlbumPreviewInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _AlbumPreviewInfo value)  $default,){
final _that = this;
switch (_that) {
case _AlbumPreviewInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _AlbumPreviewInfo value)?  $default,){
final _that = this;
switch (_that) {
case _AlbumPreviewInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 count,  List<PhotoInfo> covers,  PlatformInt64? newestWallMs)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _AlbumPreviewInfo() when $default != null:
return $default(_that.count,_that.covers,_that.newestWallMs);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 count,  List<PhotoInfo> covers,  PlatformInt64? newestWallMs)  $default,) {final _that = this;
switch (_that) {
case _AlbumPreviewInfo():
return $default(_that.count,_that.covers,_that.newestWallMs);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 count,  List<PhotoInfo> covers,  PlatformInt64? newestWallMs)?  $default,) {final _that = this;
switch (_that) {
case _AlbumPreviewInfo() when $default != null:
return $default(_that.count,_that.covers,_that.newestWallMs);case _:
  return null;

}
}

}

/// @nodoc


class _AlbumPreviewInfo implements AlbumPreviewInfo {
  const _AlbumPreviewInfo({required this.count, required  List<PhotoInfo> covers, this.newestWallMs}): _covers = covers;
  

@override final  PlatformInt64 count;
 final  List<PhotoInfo> _covers;
@override List<PhotoInfo> get covers {
  if (_covers is EqualUnmodifiableListView) return _covers;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_covers);
}

@override final  PlatformInt64? newestWallMs;

/// Create a copy of AlbumPreviewInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$AlbumPreviewInfoCopyWith<_AlbumPreviewInfo> get copyWith => __$AlbumPreviewInfoCopyWithImpl<_AlbumPreviewInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _AlbumPreviewInfo&&(identical(other.count, count) || other.count == count)&&const DeepCollectionEquality().equals(other.covers, _covers)&&(identical(other.newestWallMs, newestWallMs) || other.newestWallMs == newestWallMs));
}


@override
int get hashCode {
    return Object.hash(runtimeType,count,const DeepCollectionEquality().hash(_covers),newestWallMs);
}

@override
String toString() {
    return 'AlbumPreviewInfo(count: $count, covers: $covers, newestWallMs: $newestWallMs)';
}


}

/// @nodoc
abstract mixin class _$AlbumPreviewInfoCopyWith<$Res> implements $AlbumPreviewInfoCopyWith<$Res> {
  factory _$AlbumPreviewInfoCopyWith(_AlbumPreviewInfo value, $Res Function(_AlbumPreviewInfo) _then) = __$AlbumPreviewInfoCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 count, List<PhotoInfo> covers, PlatformInt64? newestWallMs
});




}
/// @nodoc
class __$AlbumPreviewInfoCopyWithImpl<$Res>
    implements _$AlbumPreviewInfoCopyWith<$Res> {
  __$AlbumPreviewInfoCopyWithImpl(this._self, this._then);

  final _AlbumPreviewInfo _self;
  final $Res Function(_AlbumPreviewInfo) _then;

/// Create a copy of AlbumPreviewInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? count = null,Object? covers = null,Object? newestWallMs = freezed,}) {
  return _then(_AlbumPreviewInfo(
count: null == count ? _self.count : count // ignore: cast_nullable_to_non_nullable
as PlatformInt64,covers: null == covers ? _self._covers : covers // ignore: cast_nullable_to_non_nullable
as List<PhotoInfo>,newestWallMs: freezed == newestWallMs ? _self.newestWallMs : newestWallMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}


}

/// @nodoc
mixin _$AlbumSortInfo {

 String get sort; bool get ascending;
/// Create a copy of AlbumSortInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$AlbumSortInfoCopyWith<AlbumSortInfo> get copyWith => _$AlbumSortInfoCopyWithImpl<AlbumSortInfo>(this as AlbumSortInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as AlbumSortInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is AlbumSortInfo&&(identical(other.sort, _this.sort) || other.sort == _this.sort)&&(identical(other.ascending, _this.ascending) || other.ascending == _this.ascending));
}


@override
int get hashCode {
  final _this = this as AlbumSortInfo;
  return Object.hash(runtimeType,_this.sort,_this.ascending);
}

@override
String toString() {
  final _this = this as AlbumSortInfo;
  return 'AlbumSortInfo(sort: ${_this.sort}, ascending: ${_this.ascending})';
}


}

/// @nodoc
abstract mixin class $AlbumSortInfoCopyWith<$Res>  {
  factory $AlbumSortInfoCopyWith(AlbumSortInfo value, $Res Function(AlbumSortInfo) _then) = _$AlbumSortInfoCopyWithImpl;
@useResult
$Res call({
 String sort, bool ascending
});




}
/// @nodoc
class _$AlbumSortInfoCopyWithImpl<$Res>
    implements $AlbumSortInfoCopyWith<$Res> {
  _$AlbumSortInfoCopyWithImpl(this._self, this._then);

  final AlbumSortInfo _self;
  final $Res Function(AlbumSortInfo) _then;

/// Create a copy of AlbumSortInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? sort = null,Object? ascending = null,}) {
  return _then(AlbumSortInfo(
sort: null == sort ? _self.sort : sort // ignore: cast_nullable_to_non_nullable
as String,ascending: null == ascending ? _self.ascending : ascending // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [AlbumSortInfo].
extension AlbumSortInfoPatterns on AlbumSortInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _AlbumSortInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _AlbumSortInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _AlbumSortInfo value)  $default,){
final _that = this;
switch (_that) {
case _AlbumSortInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _AlbumSortInfo value)?  $default,){
final _that = this;
switch (_that) {
case _AlbumSortInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String sort,  bool ascending)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _AlbumSortInfo() when $default != null:
return $default(_that.sort,_that.ascending);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String sort,  bool ascending)  $default,) {final _that = this;
switch (_that) {
case _AlbumSortInfo():
return $default(_that.sort,_that.ascending);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String sort,  bool ascending)?  $default,) {final _that = this;
switch (_that) {
case _AlbumSortInfo() when $default != null:
return $default(_that.sort,_that.ascending);case _:
  return null;

}
}

}

/// @nodoc


class _AlbumSortInfo implements AlbumSortInfo {
  const _AlbumSortInfo({required this.sort, required this.ascending});
  

@override final  String sort;
@override final  bool ascending;

/// Create a copy of AlbumSortInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$AlbumSortInfoCopyWith<_AlbumSortInfo> get copyWith => __$AlbumSortInfoCopyWithImpl<_AlbumSortInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _AlbumSortInfo&&(identical(other.sort, sort) || other.sort == sort)&&(identical(other.ascending, ascending) || other.ascending == ascending));
}


@override
int get hashCode {
    return Object.hash(runtimeType,sort,ascending);
}

@override
String toString() {
    return 'AlbumSortInfo(sort: $sort, ascending: $ascending)';
}


}

/// @nodoc
abstract mixin class _$AlbumSortInfoCopyWith<$Res> implements $AlbumSortInfoCopyWith<$Res> {
  factory _$AlbumSortInfoCopyWith(_AlbumSortInfo value, $Res Function(_AlbumSortInfo) _then) = __$AlbumSortInfoCopyWithImpl;
@override @useResult
$Res call({
 String sort, bool ascending
});




}
/// @nodoc
class __$AlbumSortInfoCopyWithImpl<$Res>
    implements _$AlbumSortInfoCopyWith<$Res> {
  __$AlbumSortInfoCopyWithImpl(this._self, this._then);

  final _AlbumSortInfo _self;
  final $Res Function(_AlbumSortInfo) _then;

/// Create a copy of AlbumSortInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? sort = null,Object? ascending = null,}) {
  return _then(_AlbumSortInfo(
sort: null == sort ? _self.sort : sort // ignore: cast_nullable_to_non_nullable
as String,ascending: null == ascending ? _self.ascending : ascending // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$ApiError {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ApiError);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'ApiError()';
}


}

/// @nodoc
class $ApiErrorCopyWith<$Res>  {
$ApiErrorCopyWith(ApiError _, $Res Function(ApiError) __);
}


/// Adds pattern-matching-related methods to [ApiError].
extension ApiErrorPatterns on ApiError {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( ApiError_Failed value)?  failed,TResult Function( ApiError_Cancelled value)?  cancelled,required TResult orElse(),}){
final _that = this;
switch (_that) {
case ApiError_Failed() when failed != null:
return failed(_that);case ApiError_Cancelled() when cancelled != null:
return cancelled(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( ApiError_Failed value)  failed,required TResult Function( ApiError_Cancelled value)  cancelled,}){
final _that = this;
switch (_that) {
case ApiError_Failed():
return failed(_that);case ApiError_Cancelled():
return cancelled(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( ApiError_Failed value)?  failed,TResult? Function( ApiError_Cancelled value)?  cancelled,}){
final _that = this;
switch (_that) {
case ApiError_Failed() when failed != null:
return failed(_that);case ApiError_Cancelled() when cancelled != null:
return cancelled(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( String message)?  failed,TResult Function()?  cancelled,required TResult orElse(),}) {final _that = this;
switch (_that) {
case ApiError_Failed() when failed != null:
return failed(_that.message);case ApiError_Cancelled() when cancelled != null:
return cancelled();case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( String message)  failed,required TResult Function()  cancelled,}) {final _that = this;
switch (_that) {
case ApiError_Failed():
return failed(_that.message);case ApiError_Cancelled():
return cancelled();}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( String message)?  failed,TResult? Function()?  cancelled,}) {final _that = this;
switch (_that) {
case ApiError_Failed() when failed != null:
return failed(_that.message);case ApiError_Cancelled() when cancelled != null:
return cancelled();case _:
  return null;

}
}

}

/// @nodoc


class ApiError_Failed extends ApiError {
  const ApiError_Failed({required this.message}): super._();
  

 final  String message;

/// Create a copy of ApiError
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ApiError_FailedCopyWith<ApiError_Failed> get copyWith => _$ApiError_FailedCopyWithImpl<ApiError_Failed>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ApiError_Failed&&(identical(other.message, message) || other.message == message));
}


@override
int get hashCode {
    return Object.hash(runtimeType,message);
}

@override
String toString() {
    return 'ApiError.failed(message: $message)';
}


}

/// @nodoc
abstract mixin class $ApiError_FailedCopyWith<$Res> implements $ApiErrorCopyWith<$Res> {
  factory $ApiError_FailedCopyWith(ApiError_Failed value, $Res Function(ApiError_Failed) _then) = _$ApiError_FailedCopyWithImpl;
@useResult
$Res call({
 String message
});




}
/// @nodoc
class _$ApiError_FailedCopyWithImpl<$Res>
    implements $ApiError_FailedCopyWith<$Res> {
  _$ApiError_FailedCopyWithImpl(this._self, this._then);

  final ApiError_Failed _self;
  final $Res Function(ApiError_Failed) _then;

/// Create a copy of ApiError
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? message = null,}) {
  return _then(ApiError_Failed(
message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class ApiError_Cancelled extends ApiError {
  const ApiError_Cancelled(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ApiError_Cancelled);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'ApiError.cancelled()';
}


}




/// @nodoc
mixin _$BackupConflictInfo {

 String get assetId; String get message; PlatformInt64 get atMs;
/// Create a copy of BackupConflictInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$BackupConflictInfoCopyWith<BackupConflictInfo> get copyWith => _$BackupConflictInfoCopyWithImpl<BackupConflictInfo>(this as BackupConflictInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as BackupConflictInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is BackupConflictInfo&&(identical(other.assetId, _this.assetId) || other.assetId == _this.assetId)&&(identical(other.message, _this.message) || other.message == _this.message)&&(identical(other.atMs, _this.atMs) || other.atMs == _this.atMs));
}


@override
int get hashCode {
  final _this = this as BackupConflictInfo;
  return Object.hash(runtimeType,_this.assetId,_this.message,_this.atMs);
}

@override
String toString() {
  final _this = this as BackupConflictInfo;
  return 'BackupConflictInfo(assetId: ${_this.assetId}, message: ${_this.message}, atMs: ${_this.atMs})';
}


}

/// @nodoc
abstract mixin class $BackupConflictInfoCopyWith<$Res>  {
  factory $BackupConflictInfoCopyWith(BackupConflictInfo value, $Res Function(BackupConflictInfo) _then) = _$BackupConflictInfoCopyWithImpl;
@useResult
$Res call({
 String assetId, String message, PlatformInt64 atMs
});




}
/// @nodoc
class _$BackupConflictInfoCopyWithImpl<$Res>
    implements $BackupConflictInfoCopyWith<$Res> {
  _$BackupConflictInfoCopyWithImpl(this._self, this._then);

  final BackupConflictInfo _self;
  final $Res Function(BackupConflictInfo) _then;

/// Create a copy of BackupConflictInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? assetId = null,Object? message = null,Object? atMs = null,}) {
  return _then(BackupConflictInfo(
assetId: null == assetId ? _self.assetId : assetId // ignore: cast_nullable_to_non_nullable
as String,message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String,atMs: null == atMs ? _self.atMs : atMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [BackupConflictInfo].
extension BackupConflictInfoPatterns on BackupConflictInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _BackupConflictInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _BackupConflictInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _BackupConflictInfo value)  $default,){
final _that = this;
switch (_that) {
case _BackupConflictInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _BackupConflictInfo value)?  $default,){
final _that = this;
switch (_that) {
case _BackupConflictInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String assetId,  String message,  PlatformInt64 atMs)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _BackupConflictInfo() when $default != null:
return $default(_that.assetId,_that.message,_that.atMs);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String assetId,  String message,  PlatformInt64 atMs)  $default,) {final _that = this;
switch (_that) {
case _BackupConflictInfo():
return $default(_that.assetId,_that.message,_that.atMs);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String assetId,  String message,  PlatformInt64 atMs)?  $default,) {final _that = this;
switch (_that) {
case _BackupConflictInfo() when $default != null:
return $default(_that.assetId,_that.message,_that.atMs);case _:
  return null;

}
}

}

/// @nodoc


class _BackupConflictInfo implements BackupConflictInfo {
  const _BackupConflictInfo({required this.assetId, required this.message, required this.atMs});
  

@override final  String assetId;
@override final  String message;
@override final  PlatformInt64 atMs;

/// Create a copy of BackupConflictInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$BackupConflictInfoCopyWith<_BackupConflictInfo> get copyWith => __$BackupConflictInfoCopyWithImpl<_BackupConflictInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _BackupConflictInfo&&(identical(other.assetId, assetId) || other.assetId == assetId)&&(identical(other.message, message) || other.message == message)&&(identical(other.atMs, atMs) || other.atMs == atMs));
}


@override
int get hashCode {
    return Object.hash(runtimeType,assetId,message,atMs);
}

@override
String toString() {
    return 'BackupConflictInfo(assetId: $assetId, message: $message, atMs: $atMs)';
}


}

/// @nodoc
abstract mixin class _$BackupConflictInfoCopyWith<$Res> implements $BackupConflictInfoCopyWith<$Res> {
  factory _$BackupConflictInfoCopyWith(_BackupConflictInfo value, $Res Function(_BackupConflictInfo) _then) = __$BackupConflictInfoCopyWithImpl;
@override @useResult
$Res call({
 String assetId, String message, PlatformInt64 atMs
});




}
/// @nodoc
class __$BackupConflictInfoCopyWithImpl<$Res>
    implements _$BackupConflictInfoCopyWith<$Res> {
  __$BackupConflictInfoCopyWithImpl(this._self, this._then);

  final _BackupConflictInfo _self;
  final $Res Function(_BackupConflictInfo) _then;

/// Create a copy of BackupConflictInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? assetId = null,Object? message = null,Object? atMs = null,}) {
  return _then(_BackupConflictInfo(
assetId: null == assetId ? _self.assetId : assetId // ignore: cast_nullable_to_non_nullable
as String,message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String,atMs: null == atMs ? _self.atMs : atMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$CacheUsage {

 PlatformInt64 get bytes; PlatformInt64 get files;
/// Create a copy of CacheUsage
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CacheUsageCopyWith<CacheUsage> get copyWith => _$CacheUsageCopyWithImpl<CacheUsage>(this as CacheUsage, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as CacheUsage;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CacheUsage&&(identical(other.bytes, _this.bytes) || other.bytes == _this.bytes)&&(identical(other.files, _this.files) || other.files == _this.files));
}


@override
int get hashCode {
  final _this = this as CacheUsage;
  return Object.hash(runtimeType,_this.bytes,_this.files);
}

@override
String toString() {
  final _this = this as CacheUsage;
  return 'CacheUsage(bytes: ${_this.bytes}, files: ${_this.files})';
}


}

/// @nodoc
abstract mixin class $CacheUsageCopyWith<$Res>  {
  factory $CacheUsageCopyWith(CacheUsage value, $Res Function(CacheUsage) _then) = _$CacheUsageCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 bytes, PlatformInt64 files
});




}
/// @nodoc
class _$CacheUsageCopyWithImpl<$Res>
    implements $CacheUsageCopyWith<$Res> {
  _$CacheUsageCopyWithImpl(this._self, this._then);

  final CacheUsage _self;
  final $Res Function(CacheUsage) _then;

/// Create a copy of CacheUsage
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? bytes = null,Object? files = null,}) {
  return _then(CacheUsage(
bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,files: null == files ? _self.files : files // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [CacheUsage].
extension CacheUsagePatterns on CacheUsage {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _CacheUsage value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _CacheUsage() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _CacheUsage value)  $default,){
final _that = this;
switch (_that) {
case _CacheUsage():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _CacheUsage value)?  $default,){
final _that = this;
switch (_that) {
case _CacheUsage() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 bytes,  PlatformInt64 files)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _CacheUsage() when $default != null:
return $default(_that.bytes,_that.files);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 bytes,  PlatformInt64 files)  $default,) {final _that = this;
switch (_that) {
case _CacheUsage():
return $default(_that.bytes,_that.files);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 bytes,  PlatformInt64 files)?  $default,) {final _that = this;
switch (_that) {
case _CacheUsage() when $default != null:
return $default(_that.bytes,_that.files);case _:
  return null;

}
}

}

/// @nodoc


class _CacheUsage implements CacheUsage {
  const _CacheUsage({required this.bytes, required this.files});
  

@override final  PlatformInt64 bytes;
@override final  PlatformInt64 files;

/// Create a copy of CacheUsage
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$CacheUsageCopyWith<_CacheUsage> get copyWith => __$CacheUsageCopyWithImpl<_CacheUsage>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _CacheUsage&&(identical(other.bytes, bytes) || other.bytes == bytes)&&(identical(other.files, files) || other.files == files));
}


@override
int get hashCode {
    return Object.hash(runtimeType,bytes,files);
}

@override
String toString() {
    return 'CacheUsage(bytes: $bytes, files: $files)';
}


}

/// @nodoc
abstract mixin class _$CacheUsageCopyWith<$Res> implements $CacheUsageCopyWith<$Res> {
  factory _$CacheUsageCopyWith(_CacheUsage value, $Res Function(_CacheUsage) _then) = __$CacheUsageCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 bytes, PlatformInt64 files
});




}
/// @nodoc
class __$CacheUsageCopyWithImpl<$Res>
    implements _$CacheUsageCopyWith<$Res> {
  __$CacheUsageCopyWithImpl(this._self, this._then);

  final _CacheUsage _self;
  final $Res Function(_CacheUsage) _then;

/// Create a copy of CacheUsage
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? bytes = null,Object? files = null,}) {
  return _then(_CacheUsage(
bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,files: null == files ? _self.files : files // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$ClipSourceInfo {

 String get location; bool get isUrl;
/// Create a copy of ClipSourceInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ClipSourceInfoCopyWith<ClipSourceInfo> get copyWith => _$ClipSourceInfoCopyWithImpl<ClipSourceInfo>(this as ClipSourceInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ClipSourceInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ClipSourceInfo&&(identical(other.location, _this.location) || other.location == _this.location)&&(identical(other.isUrl, _this.isUrl) || other.isUrl == _this.isUrl));
}


@override
int get hashCode {
  final _this = this as ClipSourceInfo;
  return Object.hash(runtimeType,_this.location,_this.isUrl);
}

@override
String toString() {
  final _this = this as ClipSourceInfo;
  return 'ClipSourceInfo(location: ${_this.location}, isUrl: ${_this.isUrl})';
}


}

/// @nodoc
abstract mixin class $ClipSourceInfoCopyWith<$Res>  {
  factory $ClipSourceInfoCopyWith(ClipSourceInfo value, $Res Function(ClipSourceInfo) _then) = _$ClipSourceInfoCopyWithImpl;
@useResult
$Res call({
 String location, bool isUrl
});




}
/// @nodoc
class _$ClipSourceInfoCopyWithImpl<$Res>
    implements $ClipSourceInfoCopyWith<$Res> {
  _$ClipSourceInfoCopyWithImpl(this._self, this._then);

  final ClipSourceInfo _self;
  final $Res Function(ClipSourceInfo) _then;

/// Create a copy of ClipSourceInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? location = null,Object? isUrl = null,}) {
  return _then(ClipSourceInfo(
location: null == location ? _self.location : location // ignore: cast_nullable_to_non_nullable
as String,isUrl: null == isUrl ? _self.isUrl : isUrl // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [ClipSourceInfo].
extension ClipSourceInfoPatterns on ClipSourceInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ClipSourceInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ClipSourceInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ClipSourceInfo value)  $default,){
final _that = this;
switch (_that) {
case _ClipSourceInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ClipSourceInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ClipSourceInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String location,  bool isUrl)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ClipSourceInfo() when $default != null:
return $default(_that.location,_that.isUrl);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String location,  bool isUrl)  $default,) {final _that = this;
switch (_that) {
case _ClipSourceInfo():
return $default(_that.location,_that.isUrl);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String location,  bool isUrl)?  $default,) {final _that = this;
switch (_that) {
case _ClipSourceInfo() when $default != null:
return $default(_that.location,_that.isUrl);case _:
  return null;

}
}

}

/// @nodoc


class _ClipSourceInfo implements ClipSourceInfo {
  const _ClipSourceInfo({required this.location, required this.isUrl});
  

@override final  String location;
@override final  bool isUrl;

/// Create a copy of ClipSourceInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ClipSourceInfoCopyWith<_ClipSourceInfo> get copyWith => __$ClipSourceInfoCopyWithImpl<_ClipSourceInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ClipSourceInfo&&(identical(other.location, location) || other.location == location)&&(identical(other.isUrl, isUrl) || other.isUrl == isUrl));
}


@override
int get hashCode {
    return Object.hash(runtimeType,location,isUrl);
}

@override
String toString() {
    return 'ClipSourceInfo(location: $location, isUrl: $isUrl)';
}


}

/// @nodoc
abstract mixin class _$ClipSourceInfoCopyWith<$Res> implements $ClipSourceInfoCopyWith<$Res> {
  factory _$ClipSourceInfoCopyWith(_ClipSourceInfo value, $Res Function(_ClipSourceInfo) _then) = __$ClipSourceInfoCopyWithImpl;
@override @useResult
$Res call({
 String location, bool isUrl
});




}
/// @nodoc
class __$ClipSourceInfoCopyWithImpl<$Res>
    implements _$ClipSourceInfoCopyWith<$Res> {
  __$ClipSourceInfoCopyWithImpl(this._self, this._then);

  final _ClipSourceInfo _self;
  final $Res Function(_ClipSourceInfo) _then;

/// Create a copy of ClipSourceInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? location = null,Object? isUrl = null,}) {
  return _then(_ClipSourceInfo(
location: null == location ? _self.location : location // ignore: cast_nullable_to_non_nullable
as String,isUrl: null == isUrl ? _self.isUrl : isUrl // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$CommitInfo {

 String get ts; String get rootHash; String? get parentHash; PlatformInt64 get seq; PlatformInt64 get changes; String get title; String get kind; List<String> get thumbnails; PlatformInt64 get items; String? get note; String get day; String get time;
/// Create a copy of CommitInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CommitInfoCopyWith<CommitInfo> get copyWith => _$CommitInfoCopyWithImpl<CommitInfo>(this as CommitInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as CommitInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CommitInfo&&(identical(other.ts, _this.ts) || other.ts == _this.ts)&&(identical(other.rootHash, _this.rootHash) || other.rootHash == _this.rootHash)&&(identical(other.parentHash, _this.parentHash) || other.parentHash == _this.parentHash)&&(identical(other.seq, _this.seq) || other.seq == _this.seq)&&(identical(other.changes, _this.changes) || other.changes == _this.changes)&&(identical(other.title, _this.title) || other.title == _this.title)&&(identical(other.kind, _this.kind) || other.kind == _this.kind)&&const DeepCollectionEquality().equals(other.thumbnails, _this.thumbnails)&&(identical(other.items, _this.items) || other.items == _this.items)&&(identical(other.note, _this.note) || other.note == _this.note)&&(identical(other.day, _this.day) || other.day == _this.day)&&(identical(other.time, _this.time) || other.time == _this.time));
}


@override
int get hashCode {
  final _this = this as CommitInfo;
  return Object.hash(runtimeType,_this.ts,_this.rootHash,_this.parentHash,_this.seq,_this.changes,_this.title,_this.kind,const DeepCollectionEquality().hash(_this.thumbnails),_this.items,_this.note,_this.day,_this.time);
}

@override
String toString() {
  final _this = this as CommitInfo;
  return 'CommitInfo(ts: ${_this.ts}, rootHash: ${_this.rootHash}, parentHash: ${_this.parentHash}, seq: ${_this.seq}, changes: ${_this.changes}, title: ${_this.title}, kind: ${_this.kind}, thumbnails: ${_this.thumbnails}, items: ${_this.items}, note: ${_this.note}, day: ${_this.day}, time: ${_this.time})';
}


}

/// @nodoc
abstract mixin class $CommitInfoCopyWith<$Res>  {
  factory $CommitInfoCopyWith(CommitInfo value, $Res Function(CommitInfo) _then) = _$CommitInfoCopyWithImpl;
@useResult
$Res call({
 String ts, String rootHash, String? parentHash, PlatformInt64 seq, PlatformInt64 changes, String title, String kind, List<String> thumbnails, PlatformInt64 items, String? note, String day, String time
});




}
/// @nodoc
class _$CommitInfoCopyWithImpl<$Res>
    implements $CommitInfoCopyWith<$Res> {
  _$CommitInfoCopyWithImpl(this._self, this._then);

  final CommitInfo _self;
  final $Res Function(CommitInfo) _then;

/// Create a copy of CommitInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? ts = null,Object? rootHash = null,Object? parentHash = freezed,Object? seq = null,Object? changes = null,Object? title = null,Object? kind = null,Object? thumbnails = null,Object? items = null,Object? note = freezed,Object? day = null,Object? time = null,}) {
  return _then(CommitInfo(
ts: null == ts ? _self.ts : ts // ignore: cast_nullable_to_non_nullable
as String,rootHash: null == rootHash ? _self.rootHash : rootHash // ignore: cast_nullable_to_non_nullable
as String,parentHash: freezed == parentHash ? _self.parentHash : parentHash // ignore: cast_nullable_to_non_nullable
as String?,seq: null == seq ? _self.seq : seq // ignore: cast_nullable_to_non_nullable
as PlatformInt64,changes: null == changes ? _self.changes : changes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,thumbnails: null == thumbnails ? _self.thumbnails : thumbnails // ignore: cast_nullable_to_non_nullable
as List<String>,items: null == items ? _self.items : items // ignore: cast_nullable_to_non_nullable
as PlatformInt64,note: freezed == note ? _self.note : note // ignore: cast_nullable_to_non_nullable
as String?,day: null == day ? _self.day : day // ignore: cast_nullable_to_non_nullable
as String,time: null == time ? _self.time : time // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [CommitInfo].
extension CommitInfoPatterns on CommitInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _CommitInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _CommitInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _CommitInfo value)  $default,){
final _that = this;
switch (_that) {
case _CommitInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _CommitInfo value)?  $default,){
final _that = this;
switch (_that) {
case _CommitInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String ts,  String rootHash,  String? parentHash,  PlatformInt64 seq,  PlatformInt64 changes,  String title,  String kind,  List<String> thumbnails,  PlatformInt64 items,  String? note,  String day,  String time)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _CommitInfo() when $default != null:
return $default(_that.ts,_that.rootHash,_that.parentHash,_that.seq,_that.changes,_that.title,_that.kind,_that.thumbnails,_that.items,_that.note,_that.day,_that.time);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String ts,  String rootHash,  String? parentHash,  PlatformInt64 seq,  PlatformInt64 changes,  String title,  String kind,  List<String> thumbnails,  PlatformInt64 items,  String? note,  String day,  String time)  $default,) {final _that = this;
switch (_that) {
case _CommitInfo():
return $default(_that.ts,_that.rootHash,_that.parentHash,_that.seq,_that.changes,_that.title,_that.kind,_that.thumbnails,_that.items,_that.note,_that.day,_that.time);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String ts,  String rootHash,  String? parentHash,  PlatformInt64 seq,  PlatformInt64 changes,  String title,  String kind,  List<String> thumbnails,  PlatformInt64 items,  String? note,  String day,  String time)?  $default,) {final _that = this;
switch (_that) {
case _CommitInfo() when $default != null:
return $default(_that.ts,_that.rootHash,_that.parentHash,_that.seq,_that.changes,_that.title,_that.kind,_that.thumbnails,_that.items,_that.note,_that.day,_that.time);case _:
  return null;

}
}

}

/// @nodoc


class _CommitInfo implements CommitInfo {
  const _CommitInfo({required this.ts, required this.rootHash, this.parentHash, required this.seq, required this.changes, required this.title, required this.kind, required  List<String> thumbnails, required this.items, this.note, required this.day, required this.time}): _thumbnails = thumbnails;
  

@override final  String ts;
@override final  String rootHash;
@override final  String? parentHash;
@override final  PlatformInt64 seq;
@override final  PlatformInt64 changes;
@override final  String title;
@override final  String kind;
 final  List<String> _thumbnails;
@override List<String> get thumbnails {
  if (_thumbnails is EqualUnmodifiableListView) return _thumbnails;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_thumbnails);
}

@override final  PlatformInt64 items;
@override final  String? note;
@override final  String day;
@override final  String time;

/// Create a copy of CommitInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$CommitInfoCopyWith<_CommitInfo> get copyWith => __$CommitInfoCopyWithImpl<_CommitInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _CommitInfo&&(identical(other.ts, ts) || other.ts == ts)&&(identical(other.rootHash, rootHash) || other.rootHash == rootHash)&&(identical(other.parentHash, parentHash) || other.parentHash == parentHash)&&(identical(other.seq, seq) || other.seq == seq)&&(identical(other.changes, changes) || other.changes == changes)&&(identical(other.title, title) || other.title == title)&&(identical(other.kind, kind) || other.kind == kind)&&const DeepCollectionEquality().equals(other.thumbnails, _thumbnails)&&(identical(other.items, items) || other.items == items)&&(identical(other.note, note) || other.note == note)&&(identical(other.day, day) || other.day == day)&&(identical(other.time, time) || other.time == time));
}


@override
int get hashCode {
    return Object.hash(runtimeType,ts,rootHash,parentHash,seq,changes,title,kind,const DeepCollectionEquality().hash(_thumbnails),items,note,day,time);
}

@override
String toString() {
    return 'CommitInfo(ts: $ts, rootHash: $rootHash, parentHash: $parentHash, seq: $seq, changes: $changes, title: $title, kind: $kind, thumbnails: $thumbnails, items: $items, note: $note, day: $day, time: $time)';
}


}

/// @nodoc
abstract mixin class _$CommitInfoCopyWith<$Res> implements $CommitInfoCopyWith<$Res> {
  factory _$CommitInfoCopyWith(_CommitInfo value, $Res Function(_CommitInfo) _then) = __$CommitInfoCopyWithImpl;
@override @useResult
$Res call({
 String ts, String rootHash, String? parentHash, PlatformInt64 seq, PlatformInt64 changes, String title, String kind, List<String> thumbnails, PlatformInt64 items, String? note, String day, String time
});




}
/// @nodoc
class __$CommitInfoCopyWithImpl<$Res>
    implements _$CommitInfoCopyWith<$Res> {
  __$CommitInfoCopyWithImpl(this._self, this._then);

  final _CommitInfo _self;
  final $Res Function(_CommitInfo) _then;

/// Create a copy of CommitInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? ts = null,Object? rootHash = null,Object? parentHash = freezed,Object? seq = null,Object? changes = null,Object? title = null,Object? kind = null,Object? thumbnails = null,Object? items = null,Object? note = freezed,Object? day = null,Object? time = null,}) {
  return _then(_CommitInfo(
ts: null == ts ? _self.ts : ts // ignore: cast_nullable_to_non_nullable
as String,rootHash: null == rootHash ? _self.rootHash : rootHash // ignore: cast_nullable_to_non_nullable
as String,parentHash: freezed == parentHash ? _self.parentHash : parentHash // ignore: cast_nullable_to_non_nullable
as String?,seq: null == seq ? _self.seq : seq // ignore: cast_nullable_to_non_nullable
as PlatformInt64,changes: null == changes ? _self.changes : changes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,thumbnails: null == thumbnails ? _self._thumbnails : thumbnails // ignore: cast_nullable_to_non_nullable
as List<String>,items: null == items ? _self.items : items // ignore: cast_nullable_to_non_nullable
as PlatformInt64,note: freezed == note ? _self.note : note // ignore: cast_nullable_to_non_nullable
as String?,day: null == day ? _self.day : day // ignore: cast_nullable_to_non_nullable
as String,time: null == time ? _self.time : time // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$CompareImageInfo {

 Uint8List get rgba; int get width; int get height;
/// Create a copy of CompareImageInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CompareImageInfoCopyWith<CompareImageInfo> get copyWith => _$CompareImageInfoCopyWithImpl<CompareImageInfo>(this as CompareImageInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as CompareImageInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CompareImageInfo&&const DeepCollectionEquality().equals(other.rgba, _this.rgba)&&(identical(other.width, _this.width) || other.width == _this.width)&&(identical(other.height, _this.height) || other.height == _this.height));
}


@override
int get hashCode {
  final _this = this as CompareImageInfo;
  return Object.hash(runtimeType,const DeepCollectionEquality().hash(_this.rgba),_this.width,_this.height);
}

@override
String toString() {
  final _this = this as CompareImageInfo;
  return 'CompareImageInfo(rgba: ${_this.rgba}, width: ${_this.width}, height: ${_this.height})';
}


}

/// @nodoc
abstract mixin class $CompareImageInfoCopyWith<$Res>  {
  factory $CompareImageInfoCopyWith(CompareImageInfo value, $Res Function(CompareImageInfo) _then) = _$CompareImageInfoCopyWithImpl;
@useResult
$Res call({
 Uint8List rgba, int width, int height
});




}
/// @nodoc
class _$CompareImageInfoCopyWithImpl<$Res>
    implements $CompareImageInfoCopyWith<$Res> {
  _$CompareImageInfoCopyWithImpl(this._self, this._then);

  final CompareImageInfo _self;
  final $Res Function(CompareImageInfo) _then;

/// Create a copy of CompareImageInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? rgba = null,Object? width = null,Object? height = null,}) {
  return _then(CompareImageInfo(
rgba: null == rgba ? _self.rgba : rgba // ignore: cast_nullable_to_non_nullable
as Uint8List,width: null == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as int,height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as int,
  ));
}

}


/// Adds pattern-matching-related methods to [CompareImageInfo].
extension CompareImageInfoPatterns on CompareImageInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _CompareImageInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _CompareImageInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _CompareImageInfo value)  $default,){
final _that = this;
switch (_that) {
case _CompareImageInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _CompareImageInfo value)?  $default,){
final _that = this;
switch (_that) {
case _CompareImageInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( Uint8List rgba,  int width,  int height)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _CompareImageInfo() when $default != null:
return $default(_that.rgba,_that.width,_that.height);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( Uint8List rgba,  int width,  int height)  $default,) {final _that = this;
switch (_that) {
case _CompareImageInfo():
return $default(_that.rgba,_that.width,_that.height);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( Uint8List rgba,  int width,  int height)?  $default,) {final _that = this;
switch (_that) {
case _CompareImageInfo() when $default != null:
return $default(_that.rgba,_that.width,_that.height);case _:
  return null;

}
}

}

/// @nodoc


class _CompareImageInfo implements CompareImageInfo {
  const _CompareImageInfo({required this.rgba, required this.width, required this.height});
  

@override final  Uint8List rgba;
@override final  int width;
@override final  int height;

/// Create a copy of CompareImageInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$CompareImageInfoCopyWith<_CompareImageInfo> get copyWith => __$CompareImageInfoCopyWithImpl<_CompareImageInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _CompareImageInfo&&const DeepCollectionEquality().equals(other.rgba, rgba)&&(identical(other.width, width) || other.width == width)&&(identical(other.height, height) || other.height == height));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(rgba),width,height);
}

@override
String toString() {
    return 'CompareImageInfo(rgba: $rgba, width: $width, height: $height)';
}


}

/// @nodoc
abstract mixin class _$CompareImageInfoCopyWith<$Res> implements $CompareImageInfoCopyWith<$Res> {
  factory _$CompareImageInfoCopyWith(_CompareImageInfo value, $Res Function(_CompareImageInfo) _then) = __$CompareImageInfoCopyWithImpl;
@override @useResult
$Res call({
 Uint8List rgba, int width, int height
});




}
/// @nodoc
class __$CompareImageInfoCopyWithImpl<$Res>
    implements _$CompareImageInfoCopyWith<$Res> {
  __$CompareImageInfoCopyWithImpl(this._self, this._then);

  final _CompareImageInfo _self;
  final $Res Function(_CompareImageInfo) _then;

/// Create a copy of CompareImageInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? rgba = null,Object? width = null,Object? height = null,}) {
  return _then(_CompareImageInfo(
rgba: null == rgba ? _self.rgba : rgba // ignore: cast_nullable_to_non_nullable
as Uint8List,width: null == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as int,height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as int,
  ));
}


}

/// @nodoc
mixin _$ComparedDifferenceInfo {

 double get meanDifference; double get changedShare; double get psnr; bool get resampled; double? get ssimMean; int get changedThreshold;
/// Create a copy of ComparedDifferenceInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ComparedDifferenceInfoCopyWith<ComparedDifferenceInfo> get copyWith => _$ComparedDifferenceInfoCopyWithImpl<ComparedDifferenceInfo>(this as ComparedDifferenceInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ComparedDifferenceInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ComparedDifferenceInfo&&(identical(other.meanDifference, _this.meanDifference) || other.meanDifference == _this.meanDifference)&&(identical(other.changedShare, _this.changedShare) || other.changedShare == _this.changedShare)&&(identical(other.psnr, _this.psnr) || other.psnr == _this.psnr)&&(identical(other.resampled, _this.resampled) || other.resampled == _this.resampled)&&(identical(other.ssimMean, _this.ssimMean) || other.ssimMean == _this.ssimMean)&&(identical(other.changedThreshold, _this.changedThreshold) || other.changedThreshold == _this.changedThreshold));
}


@override
int get hashCode {
  final _this = this as ComparedDifferenceInfo;
  return Object.hash(runtimeType,_this.meanDifference,_this.changedShare,_this.psnr,_this.resampled,_this.ssimMean,_this.changedThreshold);
}

@override
String toString() {
  final _this = this as ComparedDifferenceInfo;
  return 'ComparedDifferenceInfo(meanDifference: ${_this.meanDifference}, changedShare: ${_this.changedShare}, psnr: ${_this.psnr}, resampled: ${_this.resampled}, ssimMean: ${_this.ssimMean}, changedThreshold: ${_this.changedThreshold})';
}


}

/// @nodoc
abstract mixin class $ComparedDifferenceInfoCopyWith<$Res>  {
  factory $ComparedDifferenceInfoCopyWith(ComparedDifferenceInfo value, $Res Function(ComparedDifferenceInfo) _then) = _$ComparedDifferenceInfoCopyWithImpl;
@useResult
$Res call({
 double meanDifference, double changedShare, double psnr, bool resampled, double? ssimMean, int changedThreshold
});




}
/// @nodoc
class _$ComparedDifferenceInfoCopyWithImpl<$Res>
    implements $ComparedDifferenceInfoCopyWith<$Res> {
  _$ComparedDifferenceInfoCopyWithImpl(this._self, this._then);

  final ComparedDifferenceInfo _self;
  final $Res Function(ComparedDifferenceInfo) _then;

/// Create a copy of ComparedDifferenceInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? meanDifference = null,Object? changedShare = null,Object? psnr = null,Object? resampled = null,Object? ssimMean = freezed,Object? changedThreshold = null,}) {
  return _then(ComparedDifferenceInfo(
meanDifference: null == meanDifference ? _self.meanDifference : meanDifference // ignore: cast_nullable_to_non_nullable
as double,changedShare: null == changedShare ? _self.changedShare : changedShare // ignore: cast_nullable_to_non_nullable
as double,psnr: null == psnr ? _self.psnr : psnr // ignore: cast_nullable_to_non_nullable
as double,resampled: null == resampled ? _self.resampled : resampled // ignore: cast_nullable_to_non_nullable
as bool,ssimMean: freezed == ssimMean ? _self.ssimMean : ssimMean // ignore: cast_nullable_to_non_nullable
as double?,changedThreshold: null == changedThreshold ? _self.changedThreshold : changedThreshold // ignore: cast_nullable_to_non_nullable
as int,
  ));
}

}


/// Adds pattern-matching-related methods to [ComparedDifferenceInfo].
extension ComparedDifferenceInfoPatterns on ComparedDifferenceInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ComparedDifferenceInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ComparedDifferenceInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ComparedDifferenceInfo value)  $default,){
final _that = this;
switch (_that) {
case _ComparedDifferenceInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ComparedDifferenceInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ComparedDifferenceInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( double meanDifference,  double changedShare,  double psnr,  bool resampled,  double? ssimMean,  int changedThreshold)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ComparedDifferenceInfo() when $default != null:
return $default(_that.meanDifference,_that.changedShare,_that.psnr,_that.resampled,_that.ssimMean,_that.changedThreshold);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( double meanDifference,  double changedShare,  double psnr,  bool resampled,  double? ssimMean,  int changedThreshold)  $default,) {final _that = this;
switch (_that) {
case _ComparedDifferenceInfo():
return $default(_that.meanDifference,_that.changedShare,_that.psnr,_that.resampled,_that.ssimMean,_that.changedThreshold);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( double meanDifference,  double changedShare,  double psnr,  bool resampled,  double? ssimMean,  int changedThreshold)?  $default,) {final _that = this;
switch (_that) {
case _ComparedDifferenceInfo() when $default != null:
return $default(_that.meanDifference,_that.changedShare,_that.psnr,_that.resampled,_that.ssimMean,_that.changedThreshold);case _:
  return null;

}
}

}

/// @nodoc


class _ComparedDifferenceInfo implements ComparedDifferenceInfo {
  const _ComparedDifferenceInfo({required this.meanDifference, required this.changedShare, required this.psnr, required this.resampled, this.ssimMean, required this.changedThreshold});
  

@override final  double meanDifference;
@override final  double changedShare;
@override final  double psnr;
@override final  bool resampled;
@override final  double? ssimMean;
@override final  int changedThreshold;

/// Create a copy of ComparedDifferenceInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ComparedDifferenceInfoCopyWith<_ComparedDifferenceInfo> get copyWith => __$ComparedDifferenceInfoCopyWithImpl<_ComparedDifferenceInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ComparedDifferenceInfo&&(identical(other.meanDifference, meanDifference) || other.meanDifference == meanDifference)&&(identical(other.changedShare, changedShare) || other.changedShare == changedShare)&&(identical(other.psnr, psnr) || other.psnr == psnr)&&(identical(other.resampled, resampled) || other.resampled == resampled)&&(identical(other.ssimMean, ssimMean) || other.ssimMean == ssimMean)&&(identical(other.changedThreshold, changedThreshold) || other.changedThreshold == changedThreshold));
}


@override
int get hashCode {
    return Object.hash(runtimeType,meanDifference,changedShare,psnr,resampled,ssimMean,changedThreshold);
}

@override
String toString() {
    return 'ComparedDifferenceInfo(meanDifference: $meanDifference, changedShare: $changedShare, psnr: $psnr, resampled: $resampled, ssimMean: $ssimMean, changedThreshold: $changedThreshold)';
}


}

/// @nodoc
abstract mixin class _$ComparedDifferenceInfoCopyWith<$Res> implements $ComparedDifferenceInfoCopyWith<$Res> {
  factory _$ComparedDifferenceInfoCopyWith(_ComparedDifferenceInfo value, $Res Function(_ComparedDifferenceInfo) _then) = __$ComparedDifferenceInfoCopyWithImpl;
@override @useResult
$Res call({
 double meanDifference, double changedShare, double psnr, bool resampled, double? ssimMean, int changedThreshold
});




}
/// @nodoc
class __$ComparedDifferenceInfoCopyWithImpl<$Res>
    implements _$ComparedDifferenceInfoCopyWith<$Res> {
  __$ComparedDifferenceInfoCopyWithImpl(this._self, this._then);

  final _ComparedDifferenceInfo _self;
  final $Res Function(_ComparedDifferenceInfo) _then;

/// Create a copy of ComparedDifferenceInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? meanDifference = null,Object? changedShare = null,Object? psnr = null,Object? resampled = null,Object? ssimMean = freezed,Object? changedThreshold = null,}) {
  return _then(_ComparedDifferenceInfo(
meanDifference: null == meanDifference ? _self.meanDifference : meanDifference // ignore: cast_nullable_to_non_nullable
as double,changedShare: null == changedShare ? _self.changedShare : changedShare // ignore: cast_nullable_to_non_nullable
as double,psnr: null == psnr ? _self.psnr : psnr // ignore: cast_nullable_to_non_nullable
as double,resampled: null == resampled ? _self.resampled : resampled // ignore: cast_nullable_to_non_nullable
as bool,ssimMean: freezed == ssimMean ? _self.ssimMean : ssimMean // ignore: cast_nullable_to_non_nullable
as double?,changedThreshold: null == changedThreshold ? _self.changedThreshold : changedThreshold // ignore: cast_nullable_to_non_nullable
as int,
  ));
}


}

/// @nodoc
mixin _$ComparedPictureInfo {

 int get width; int get height; PlatformInt64 get fileBytes; double get bitsPerPixel; int? get jpegQuality; double get noise; double get blockiness; double get detail;
/// Create a copy of ComparedPictureInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ComparedPictureInfoCopyWith<ComparedPictureInfo> get copyWith => _$ComparedPictureInfoCopyWithImpl<ComparedPictureInfo>(this as ComparedPictureInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ComparedPictureInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ComparedPictureInfo&&(identical(other.width, _this.width) || other.width == _this.width)&&(identical(other.height, _this.height) || other.height == _this.height)&&(identical(other.fileBytes, _this.fileBytes) || other.fileBytes == _this.fileBytes)&&(identical(other.bitsPerPixel, _this.bitsPerPixel) || other.bitsPerPixel == _this.bitsPerPixel)&&(identical(other.jpegQuality, _this.jpegQuality) || other.jpegQuality == _this.jpegQuality)&&(identical(other.noise, _this.noise) || other.noise == _this.noise)&&(identical(other.blockiness, _this.blockiness) || other.blockiness == _this.blockiness)&&(identical(other.detail, _this.detail) || other.detail == _this.detail));
}


@override
int get hashCode {
  final _this = this as ComparedPictureInfo;
  return Object.hash(runtimeType,_this.width,_this.height,_this.fileBytes,_this.bitsPerPixel,_this.jpegQuality,_this.noise,_this.blockiness,_this.detail);
}

@override
String toString() {
  final _this = this as ComparedPictureInfo;
  return 'ComparedPictureInfo(width: ${_this.width}, height: ${_this.height}, fileBytes: ${_this.fileBytes}, bitsPerPixel: ${_this.bitsPerPixel}, jpegQuality: ${_this.jpegQuality}, noise: ${_this.noise}, blockiness: ${_this.blockiness}, detail: ${_this.detail})';
}


}

/// @nodoc
abstract mixin class $ComparedPictureInfoCopyWith<$Res>  {
  factory $ComparedPictureInfoCopyWith(ComparedPictureInfo value, $Res Function(ComparedPictureInfo) _then) = _$ComparedPictureInfoCopyWithImpl;
@useResult
$Res call({
 int width, int height, PlatformInt64 fileBytes, double bitsPerPixel, int? jpegQuality, double noise, double blockiness, double detail
});




}
/// @nodoc
class _$ComparedPictureInfoCopyWithImpl<$Res>
    implements $ComparedPictureInfoCopyWith<$Res> {
  _$ComparedPictureInfoCopyWithImpl(this._self, this._then);

  final ComparedPictureInfo _self;
  final $Res Function(ComparedPictureInfo) _then;

/// Create a copy of ComparedPictureInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? width = null,Object? height = null,Object? fileBytes = null,Object? bitsPerPixel = null,Object? jpegQuality = freezed,Object? noise = null,Object? blockiness = null,Object? detail = null,}) {
  return _then(ComparedPictureInfo(
width: null == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as int,height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as int,fileBytes: null == fileBytes ? _self.fileBytes : fileBytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bitsPerPixel: null == bitsPerPixel ? _self.bitsPerPixel : bitsPerPixel // ignore: cast_nullable_to_non_nullable
as double,jpegQuality: freezed == jpegQuality ? _self.jpegQuality : jpegQuality // ignore: cast_nullable_to_non_nullable
as int?,noise: null == noise ? _self.noise : noise // ignore: cast_nullable_to_non_nullable
as double,blockiness: null == blockiness ? _self.blockiness : blockiness // ignore: cast_nullable_to_non_nullable
as double,detail: null == detail ? _self.detail : detail // ignore: cast_nullable_to_non_nullable
as double,
  ));
}

}


/// Adds pattern-matching-related methods to [ComparedPictureInfo].
extension ComparedPictureInfoPatterns on ComparedPictureInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ComparedPictureInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ComparedPictureInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ComparedPictureInfo value)  $default,){
final _that = this;
switch (_that) {
case _ComparedPictureInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ComparedPictureInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ComparedPictureInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( int width,  int height,  PlatformInt64 fileBytes,  double bitsPerPixel,  int? jpegQuality,  double noise,  double blockiness,  double detail)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ComparedPictureInfo() when $default != null:
return $default(_that.width,_that.height,_that.fileBytes,_that.bitsPerPixel,_that.jpegQuality,_that.noise,_that.blockiness,_that.detail);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( int width,  int height,  PlatformInt64 fileBytes,  double bitsPerPixel,  int? jpegQuality,  double noise,  double blockiness,  double detail)  $default,) {final _that = this;
switch (_that) {
case _ComparedPictureInfo():
return $default(_that.width,_that.height,_that.fileBytes,_that.bitsPerPixel,_that.jpegQuality,_that.noise,_that.blockiness,_that.detail);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( int width,  int height,  PlatformInt64 fileBytes,  double bitsPerPixel,  int? jpegQuality,  double noise,  double blockiness,  double detail)?  $default,) {final _that = this;
switch (_that) {
case _ComparedPictureInfo() when $default != null:
return $default(_that.width,_that.height,_that.fileBytes,_that.bitsPerPixel,_that.jpegQuality,_that.noise,_that.blockiness,_that.detail);case _:
  return null;

}
}

}

/// @nodoc


class _ComparedPictureInfo implements ComparedPictureInfo {
  const _ComparedPictureInfo({required this.width, required this.height, required this.fileBytes, required this.bitsPerPixel, this.jpegQuality, required this.noise, required this.blockiness, required this.detail});
  

@override final  int width;
@override final  int height;
@override final  PlatformInt64 fileBytes;
@override final  double bitsPerPixel;
@override final  int? jpegQuality;
@override final  double noise;
@override final  double blockiness;
@override final  double detail;

/// Create a copy of ComparedPictureInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ComparedPictureInfoCopyWith<_ComparedPictureInfo> get copyWith => __$ComparedPictureInfoCopyWithImpl<_ComparedPictureInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ComparedPictureInfo&&(identical(other.width, width) || other.width == width)&&(identical(other.height, height) || other.height == height)&&(identical(other.fileBytes, fileBytes) || other.fileBytes == fileBytes)&&(identical(other.bitsPerPixel, bitsPerPixel) || other.bitsPerPixel == bitsPerPixel)&&(identical(other.jpegQuality, jpegQuality) || other.jpegQuality == jpegQuality)&&(identical(other.noise, noise) || other.noise == noise)&&(identical(other.blockiness, blockiness) || other.blockiness == blockiness)&&(identical(other.detail, detail) || other.detail == detail));
}


@override
int get hashCode {
    return Object.hash(runtimeType,width,height,fileBytes,bitsPerPixel,jpegQuality,noise,blockiness,detail);
}

@override
String toString() {
    return 'ComparedPictureInfo(width: $width, height: $height, fileBytes: $fileBytes, bitsPerPixel: $bitsPerPixel, jpegQuality: $jpegQuality, noise: $noise, blockiness: $blockiness, detail: $detail)';
}


}

/// @nodoc
abstract mixin class _$ComparedPictureInfoCopyWith<$Res> implements $ComparedPictureInfoCopyWith<$Res> {
  factory _$ComparedPictureInfoCopyWith(_ComparedPictureInfo value, $Res Function(_ComparedPictureInfo) _then) = __$ComparedPictureInfoCopyWithImpl;
@override @useResult
$Res call({
 int width, int height, PlatformInt64 fileBytes, double bitsPerPixel, int? jpegQuality, double noise, double blockiness, double detail
});




}
/// @nodoc
class __$ComparedPictureInfoCopyWithImpl<$Res>
    implements _$ComparedPictureInfoCopyWith<$Res> {
  __$ComparedPictureInfoCopyWithImpl(this._self, this._then);

  final _ComparedPictureInfo _self;
  final $Res Function(_ComparedPictureInfo) _then;

/// Create a copy of ComparedPictureInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? width = null,Object? height = null,Object? fileBytes = null,Object? bitsPerPixel = null,Object? jpegQuality = freezed,Object? noise = null,Object? blockiness = null,Object? detail = null,}) {
  return _then(_ComparedPictureInfo(
width: null == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as int,height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as int,fileBytes: null == fileBytes ? _self.fileBytes : fileBytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bitsPerPixel: null == bitsPerPixel ? _self.bitsPerPixel : bitsPerPixel // ignore: cast_nullable_to_non_nullable
as double,jpegQuality: freezed == jpegQuality ? _self.jpegQuality : jpegQuality // ignore: cast_nullable_to_non_nullable
as int?,noise: null == noise ? _self.noise : noise // ignore: cast_nullable_to_non_nullable
as double,blockiness: null == blockiness ? _self.blockiness : blockiness // ignore: cast_nullable_to_non_nullable
as double,detail: null == detail ? _self.detail : detail // ignore: cast_nullable_to_non_nullable
as double,
  ));
}


}

/// @nodoc
mixin _$Credentials {

 String get serverUrl; String get username; String get vaultId; String get vaultKeyHex; String get token;
/// Create a copy of Credentials
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CredentialsCopyWith<Credentials> get copyWith => _$CredentialsCopyWithImpl<Credentials>(this as Credentials, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as Credentials;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is Credentials&&(identical(other.serverUrl, _this.serverUrl) || other.serverUrl == _this.serverUrl)&&(identical(other.username, _this.username) || other.username == _this.username)&&(identical(other.vaultId, _this.vaultId) || other.vaultId == _this.vaultId)&&(identical(other.vaultKeyHex, _this.vaultKeyHex) || other.vaultKeyHex == _this.vaultKeyHex)&&(identical(other.token, _this.token) || other.token == _this.token));
}


@override
int get hashCode {
  final _this = this as Credentials;
  return Object.hash(runtimeType,_this.serverUrl,_this.username,_this.vaultId,_this.vaultKeyHex,_this.token);
}

@override
String toString() {
  final _this = this as Credentials;
  return 'Credentials(serverUrl: ${_this.serverUrl}, username: ${_this.username}, vaultId: ${_this.vaultId}, vaultKeyHex: ${_this.vaultKeyHex}, token: ${_this.token})';
}


}

/// @nodoc
abstract mixin class $CredentialsCopyWith<$Res>  {
  factory $CredentialsCopyWith(Credentials value, $Res Function(Credentials) _then) = _$CredentialsCopyWithImpl;
@useResult
$Res call({
 String serverUrl, String username, String vaultId, String vaultKeyHex, String token
});




}
/// @nodoc
class _$CredentialsCopyWithImpl<$Res>
    implements $CredentialsCopyWith<$Res> {
  _$CredentialsCopyWithImpl(this._self, this._then);

  final Credentials _self;
  final $Res Function(Credentials) _then;

/// Create a copy of Credentials
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? serverUrl = null,Object? username = null,Object? vaultId = null,Object? vaultKeyHex = null,Object? token = null,}) {
  return _then(Credentials(
serverUrl: null == serverUrl ? _self.serverUrl : serverUrl // ignore: cast_nullable_to_non_nullable
as String,username: null == username ? _self.username : username // ignore: cast_nullable_to_non_nullable
as String,vaultId: null == vaultId ? _self.vaultId : vaultId // ignore: cast_nullable_to_non_nullable
as String,vaultKeyHex: null == vaultKeyHex ? _self.vaultKeyHex : vaultKeyHex // ignore: cast_nullable_to_non_nullable
as String,token: null == token ? _self.token : token // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [Credentials].
extension CredentialsPatterns on Credentials {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _Credentials value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _Credentials() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _Credentials value)  $default,){
final _that = this;
switch (_that) {
case _Credentials():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _Credentials value)?  $default,){
final _that = this;
switch (_that) {
case _Credentials() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String serverUrl,  String username,  String vaultId,  String vaultKeyHex,  String token)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _Credentials() when $default != null:
return $default(_that.serverUrl,_that.username,_that.vaultId,_that.vaultKeyHex,_that.token);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String serverUrl,  String username,  String vaultId,  String vaultKeyHex,  String token)  $default,) {final _that = this;
switch (_that) {
case _Credentials():
return $default(_that.serverUrl,_that.username,_that.vaultId,_that.vaultKeyHex,_that.token);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String serverUrl,  String username,  String vaultId,  String vaultKeyHex,  String token)?  $default,) {final _that = this;
switch (_that) {
case _Credentials() when $default != null:
return $default(_that.serverUrl,_that.username,_that.vaultId,_that.vaultKeyHex,_that.token);case _:
  return null;

}
}

}

/// @nodoc


class _Credentials implements Credentials {
  const _Credentials({required this.serverUrl, required this.username, required this.vaultId, required this.vaultKeyHex, required this.token});
  

@override final  String serverUrl;
@override final  String username;
@override final  String vaultId;
@override final  String vaultKeyHex;
@override final  String token;

/// Create a copy of Credentials
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$CredentialsCopyWith<_Credentials> get copyWith => __$CredentialsCopyWithImpl<_Credentials>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _Credentials&&(identical(other.serverUrl, serverUrl) || other.serverUrl == serverUrl)&&(identical(other.username, username) || other.username == username)&&(identical(other.vaultId, vaultId) || other.vaultId == vaultId)&&(identical(other.vaultKeyHex, vaultKeyHex) || other.vaultKeyHex == vaultKeyHex)&&(identical(other.token, token) || other.token == token));
}


@override
int get hashCode {
    return Object.hash(runtimeType,serverUrl,username,vaultId,vaultKeyHex,token);
}

@override
String toString() {
    return 'Credentials(serverUrl: $serverUrl, username: $username, vaultId: $vaultId, vaultKeyHex: $vaultKeyHex, token: $token)';
}


}

/// @nodoc
abstract mixin class _$CredentialsCopyWith<$Res> implements $CredentialsCopyWith<$Res> {
  factory _$CredentialsCopyWith(_Credentials value, $Res Function(_Credentials) _then) = __$CredentialsCopyWithImpl;
@override @useResult
$Res call({
 String serverUrl, String username, String vaultId, String vaultKeyHex, String token
});




}
/// @nodoc
class __$CredentialsCopyWithImpl<$Res>
    implements _$CredentialsCopyWith<$Res> {
  __$CredentialsCopyWithImpl(this._self, this._then);

  final _Credentials _self;
  final $Res Function(_Credentials) _then;

/// Create a copy of Credentials
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? serverUrl = null,Object? username = null,Object? vaultId = null,Object? vaultKeyHex = null,Object? token = null,}) {
  return _then(_Credentials(
serverUrl: null == serverUrl ? _self.serverUrl : serverUrl // ignore: cast_nullable_to_non_nullable
as String,username: null == username ? _self.username : username // ignore: cast_nullable_to_non_nullable
as String,vaultId: null == vaultId ? _self.vaultId : vaultId // ignore: cast_nullable_to_non_nullable
as String,vaultKeyHex: null == vaultKeyHex ? _self.vaultKeyHex : vaultKeyHex // ignore: cast_nullable_to_non_nullable
as String,token: null == token ? _self.token : token // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$Dep {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is Dep);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'Dep()';
}


}

/// @nodoc
class $DepCopyWith<$Res>  {
$DepCopyWith(Dep _, $Res Function(Dep) __);
}


/// Adds pattern-matching-related methods to [Dep].
extension DepPatterns on Dep {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( Dep_Head value)?  head,TResult Function( Dep_Tree value)?  tree,TResult Function( Dep_Status value)?  status,TResult Function( Dep_Table value)?  table,TResult Function( Dep_Summary value)?  summary,TResult Function( Dep_Progress value)?  progress,required TResult orElse(),}){
final _that = this;
switch (_that) {
case Dep_Head() when head != null:
return head(_that);case Dep_Tree() when tree != null:
return tree(_that);case Dep_Status() when status != null:
return status(_that);case Dep_Table() when table != null:
return table(_that);case Dep_Summary() when summary != null:
return summary(_that);case Dep_Progress() when progress != null:
return progress(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( Dep_Head value)  head,required TResult Function( Dep_Tree value)  tree,required TResult Function( Dep_Status value)  status,required TResult Function( Dep_Table value)  table,required TResult Function( Dep_Summary value)  summary,required TResult Function( Dep_Progress value)  progress,}){
final _that = this;
switch (_that) {
case Dep_Head():
return head(_that);case Dep_Tree():
return tree(_that);case Dep_Status():
return status(_that);case Dep_Table():
return table(_that);case Dep_Summary():
return summary(_that);case Dep_Progress():
return progress(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( Dep_Head value)?  head,TResult? Function( Dep_Tree value)?  tree,TResult? Function( Dep_Status value)?  status,TResult? Function( Dep_Table value)?  table,TResult? Function( Dep_Summary value)?  summary,TResult? Function( Dep_Progress value)?  progress,}){
final _that = this;
switch (_that) {
case Dep_Head() when head != null:
return head(_that);case Dep_Tree() when tree != null:
return tree(_that);case Dep_Status() when status != null:
return status(_that);case Dep_Table() when table != null:
return table(_that);case Dep_Summary() when summary != null:
return summary(_that);case Dep_Progress() when progress != null:
return progress(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( String root)?  head,TResult Function( String root,  List<String> path)?  tree,TResult Function( String root,  List<String> path)?  status,TResult Function( String table,  KeyRange range)?  table,TResult Function()?  summary,TResult Function( String op)?  progress,required TResult orElse(),}) {final _that = this;
switch (_that) {
case Dep_Head() when head != null:
return head(_that.root);case Dep_Tree() when tree != null:
return tree(_that.root,_that.path);case Dep_Status() when status != null:
return status(_that.root,_that.path);case Dep_Table() when table != null:
return table(_that.table,_that.range);case Dep_Summary() when summary != null:
return summary();case Dep_Progress() when progress != null:
return progress(_that.op);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( String root)  head,required TResult Function( String root,  List<String> path)  tree,required TResult Function( String root,  List<String> path)  status,required TResult Function( String table,  KeyRange range)  table,required TResult Function()  summary,required TResult Function( String op)  progress,}) {final _that = this;
switch (_that) {
case Dep_Head():
return head(_that.root);case Dep_Tree():
return tree(_that.root,_that.path);case Dep_Status():
return status(_that.root,_that.path);case Dep_Table():
return table(_that.table,_that.range);case Dep_Summary():
return summary();case Dep_Progress():
return progress(_that.op);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( String root)?  head,TResult? Function( String root,  List<String> path)?  tree,TResult? Function( String root,  List<String> path)?  status,TResult? Function( String table,  KeyRange range)?  table,TResult? Function()?  summary,TResult? Function( String op)?  progress,}) {final _that = this;
switch (_that) {
case Dep_Head() when head != null:
return head(_that.root);case Dep_Tree() when tree != null:
return tree(_that.root,_that.path);case Dep_Status() when status != null:
return status(_that.root,_that.path);case Dep_Table() when table != null:
return table(_that.table,_that.range);case Dep_Summary() when summary != null:
return summary();case Dep_Progress() when progress != null:
return progress(_that.op);case _:
  return null;

}
}

}

/// @nodoc


class Dep_Head extends Dep {
  const Dep_Head({required this.root}): super._();
  

 final  String root;

/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$Dep_HeadCopyWith<Dep_Head> get copyWith => _$Dep_HeadCopyWithImpl<Dep_Head>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is Dep_Head&&(identical(other.root, root) || other.root == root));
}


@override
int get hashCode {
    return Object.hash(runtimeType,root);
}

@override
String toString() {
    return 'Dep.head(root: $root)';
}


}

/// @nodoc
abstract mixin class $Dep_HeadCopyWith<$Res> implements $DepCopyWith<$Res> {
  factory $Dep_HeadCopyWith(Dep_Head value, $Res Function(Dep_Head) _then) = _$Dep_HeadCopyWithImpl;
@useResult
$Res call({
 String root
});




}
/// @nodoc
class _$Dep_HeadCopyWithImpl<$Res>
    implements $Dep_HeadCopyWith<$Res> {
  _$Dep_HeadCopyWithImpl(this._self, this._then);

  final Dep_Head _self;
  final $Res Function(Dep_Head) _then;

/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? root = null,}) {
  return _then(Dep_Head(
root: null == root ? _self.root : root // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class Dep_Tree extends Dep {
  const Dep_Tree({required this.root, required  List<String> path}): _path = path,super._();
  

 final  String root;
 final  List<String> _path;
 List<String> get path {
  if (_path is EqualUnmodifiableListView) return _path;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_path);
}


/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$Dep_TreeCopyWith<Dep_Tree> get copyWith => _$Dep_TreeCopyWithImpl<Dep_Tree>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is Dep_Tree&&(identical(other.root, root) || other.root == root)&&const DeepCollectionEquality().equals(other.path, _path));
}


@override
int get hashCode {
    return Object.hash(runtimeType,root,const DeepCollectionEquality().hash(_path));
}

@override
String toString() {
    return 'Dep.tree(root: $root, path: $path)';
}


}

/// @nodoc
abstract mixin class $Dep_TreeCopyWith<$Res> implements $DepCopyWith<$Res> {
  factory $Dep_TreeCopyWith(Dep_Tree value, $Res Function(Dep_Tree) _then) = _$Dep_TreeCopyWithImpl;
@useResult
$Res call({
 String root, List<String> path
});




}
/// @nodoc
class _$Dep_TreeCopyWithImpl<$Res>
    implements $Dep_TreeCopyWith<$Res> {
  _$Dep_TreeCopyWithImpl(this._self, this._then);

  final Dep_Tree _self;
  final $Res Function(Dep_Tree) _then;

/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? root = null,Object? path = null,}) {
  return _then(Dep_Tree(
root: null == root ? _self.root : root // ignore: cast_nullable_to_non_nullable
as String,path: null == path ? _self._path : path // ignore: cast_nullable_to_non_nullable
as List<String>,
  ));
}


}

/// @nodoc


class Dep_Status extends Dep {
  const Dep_Status({required this.root, required  List<String> path}): _path = path,super._();
  

 final  String root;
 final  List<String> _path;
 List<String> get path {
  if (_path is EqualUnmodifiableListView) return _path;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_path);
}


/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$Dep_StatusCopyWith<Dep_Status> get copyWith => _$Dep_StatusCopyWithImpl<Dep_Status>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is Dep_Status&&(identical(other.root, root) || other.root == root)&&const DeepCollectionEquality().equals(other.path, _path));
}


@override
int get hashCode {
    return Object.hash(runtimeType,root,const DeepCollectionEquality().hash(_path));
}

@override
String toString() {
    return 'Dep.status(root: $root, path: $path)';
}


}

/// @nodoc
abstract mixin class $Dep_StatusCopyWith<$Res> implements $DepCopyWith<$Res> {
  factory $Dep_StatusCopyWith(Dep_Status value, $Res Function(Dep_Status) _then) = _$Dep_StatusCopyWithImpl;
@useResult
$Res call({
 String root, List<String> path
});




}
/// @nodoc
class _$Dep_StatusCopyWithImpl<$Res>
    implements $Dep_StatusCopyWith<$Res> {
  _$Dep_StatusCopyWithImpl(this._self, this._then);

  final Dep_Status _self;
  final $Res Function(Dep_Status) _then;

/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? root = null,Object? path = null,}) {
  return _then(Dep_Status(
root: null == root ? _self.root : root // ignore: cast_nullable_to_non_nullable
as String,path: null == path ? _self._path : path // ignore: cast_nullable_to_non_nullable
as List<String>,
  ));
}


}

/// @nodoc


class Dep_Table extends Dep {
  const Dep_Table({required this.table, required this.range}): super._();
  

 final  String table;
 final  KeyRange range;

/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$Dep_TableCopyWith<Dep_Table> get copyWith => _$Dep_TableCopyWithImpl<Dep_Table>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is Dep_Table&&(identical(other.table, table) || other.table == table)&&(identical(other.range, range) || other.range == range));
}


@override
int get hashCode {
    return Object.hash(runtimeType,table,range);
}

@override
String toString() {
    return 'Dep.table(table: $table, range: $range)';
}


}

/// @nodoc
abstract mixin class $Dep_TableCopyWith<$Res> implements $DepCopyWith<$Res> {
  factory $Dep_TableCopyWith(Dep_Table value, $Res Function(Dep_Table) _then) = _$Dep_TableCopyWithImpl;
@useResult
$Res call({
 String table, KeyRange range
});


$KeyRangeCopyWith<$Res> get range;

}
/// @nodoc
class _$Dep_TableCopyWithImpl<$Res>
    implements $Dep_TableCopyWith<$Res> {
  _$Dep_TableCopyWithImpl(this._self, this._then);

  final Dep_Table _self;
  final $Res Function(Dep_Table) _then;

/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? table = null,Object? range = null,}) {
  return _then(Dep_Table(
table: null == table ? _self.table : table // ignore: cast_nullable_to_non_nullable
as String,range: null == range ? _self.range : range // ignore: cast_nullable_to_non_nullable
as KeyRange,
  ));
}

/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$KeyRangeCopyWith<$Res> get range {
  
  return $KeyRangeCopyWith<$Res>(_self.range, (value) {
    return _then(_self.copyWith(range: value));
  });
}
}

/// @nodoc


class Dep_Summary extends Dep {
  const Dep_Summary(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is Dep_Summary);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'Dep.summary()';
}


}




/// @nodoc


class Dep_Progress extends Dep {
  const Dep_Progress({required this.op}): super._();
  

 final  String op;

/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$Dep_ProgressCopyWith<Dep_Progress> get copyWith => _$Dep_ProgressCopyWithImpl<Dep_Progress>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is Dep_Progress&&(identical(other.op, op) || other.op == op));
}


@override
int get hashCode {
    return Object.hash(runtimeType,op);
}

@override
String toString() {
    return 'Dep.progress(op: $op)';
}


}

/// @nodoc
abstract mixin class $Dep_ProgressCopyWith<$Res> implements $DepCopyWith<$Res> {
  factory $Dep_ProgressCopyWith(Dep_Progress value, $Res Function(Dep_Progress) _then) = _$Dep_ProgressCopyWithImpl;
@useResult
$Res call({
 String op
});




}
/// @nodoc
class _$Dep_ProgressCopyWithImpl<$Res>
    implements $Dep_ProgressCopyWith<$Res> {
  _$Dep_ProgressCopyWithImpl(this._self, this._then);

  final Dep_Progress _self;
  final $Res Function(Dep_Progress) _then;

/// Create a copy of Dep
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? op = null,}) {
  return _then(Dep_Progress(
op: null == op ? _self.op : op // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$DetectedFaceInfo {

 double get x; double get y; double get w; double get h; double? get quality; double? get yaw; Float32List get embedding;
/// Create a copy of DetectedFaceInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DetectedFaceInfoCopyWith<DetectedFaceInfo> get copyWith => _$DetectedFaceInfoCopyWithImpl<DetectedFaceInfo>(this as DetectedFaceInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DetectedFaceInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DetectedFaceInfo&&(identical(other.x, _this.x) || other.x == _this.x)&&(identical(other.y, _this.y) || other.y == _this.y)&&(identical(other.w, _this.w) || other.w == _this.w)&&(identical(other.h, _this.h) || other.h == _this.h)&&(identical(other.quality, _this.quality) || other.quality == _this.quality)&&(identical(other.yaw, _this.yaw) || other.yaw == _this.yaw)&&const DeepCollectionEquality().equals(other.embedding, _this.embedding));
}


@override
int get hashCode {
  final _this = this as DetectedFaceInfo;
  return Object.hash(runtimeType,_this.x,_this.y,_this.w,_this.h,_this.quality,_this.yaw,const DeepCollectionEquality().hash(_this.embedding));
}

@override
String toString() {
  final _this = this as DetectedFaceInfo;
  return 'DetectedFaceInfo(x: ${_this.x}, y: ${_this.y}, w: ${_this.w}, h: ${_this.h}, quality: ${_this.quality}, yaw: ${_this.yaw}, embedding: ${_this.embedding})';
}


}

/// @nodoc
abstract mixin class $DetectedFaceInfoCopyWith<$Res>  {
  factory $DetectedFaceInfoCopyWith(DetectedFaceInfo value, $Res Function(DetectedFaceInfo) _then) = _$DetectedFaceInfoCopyWithImpl;
@useResult
$Res call({
 double x, double y, double w, double h, double? quality, double? yaw, Float32List embedding
});




}
/// @nodoc
class _$DetectedFaceInfoCopyWithImpl<$Res>
    implements $DetectedFaceInfoCopyWith<$Res> {
  _$DetectedFaceInfoCopyWithImpl(this._self, this._then);

  final DetectedFaceInfo _self;
  final $Res Function(DetectedFaceInfo) _then;

/// Create a copy of DetectedFaceInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? x = null,Object? y = null,Object? w = null,Object? h = null,Object? quality = freezed,Object? yaw = freezed,Object? embedding = null,}) {
  return _then(DetectedFaceInfo(
x: null == x ? _self.x : x // ignore: cast_nullable_to_non_nullable
as double,y: null == y ? _self.y : y // ignore: cast_nullable_to_non_nullable
as double,w: null == w ? _self.w : w // ignore: cast_nullable_to_non_nullable
as double,h: null == h ? _self.h : h // ignore: cast_nullable_to_non_nullable
as double,quality: freezed == quality ? _self.quality : quality // ignore: cast_nullable_to_non_nullable
as double?,yaw: freezed == yaw ? _self.yaw : yaw // ignore: cast_nullable_to_non_nullable
as double?,embedding: null == embedding ? _self.embedding : embedding // ignore: cast_nullable_to_non_nullable
as Float32List,
  ));
}

}


/// Adds pattern-matching-related methods to [DetectedFaceInfo].
extension DetectedFaceInfoPatterns on DetectedFaceInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DetectedFaceInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DetectedFaceInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DetectedFaceInfo value)  $default,){
final _that = this;
switch (_that) {
case _DetectedFaceInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DetectedFaceInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DetectedFaceInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( double x,  double y,  double w,  double h,  double? quality,  double? yaw,  Float32List embedding)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DetectedFaceInfo() when $default != null:
return $default(_that.x,_that.y,_that.w,_that.h,_that.quality,_that.yaw,_that.embedding);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( double x,  double y,  double w,  double h,  double? quality,  double? yaw,  Float32List embedding)  $default,) {final _that = this;
switch (_that) {
case _DetectedFaceInfo():
return $default(_that.x,_that.y,_that.w,_that.h,_that.quality,_that.yaw,_that.embedding);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( double x,  double y,  double w,  double h,  double? quality,  double? yaw,  Float32List embedding)?  $default,) {final _that = this;
switch (_that) {
case _DetectedFaceInfo() when $default != null:
return $default(_that.x,_that.y,_that.w,_that.h,_that.quality,_that.yaw,_that.embedding);case _:
  return null;

}
}

}

/// @nodoc


class _DetectedFaceInfo implements DetectedFaceInfo {
  const _DetectedFaceInfo({required this.x, required this.y, required this.w, required this.h, this.quality, this.yaw, required this.embedding});
  

@override final  double x;
@override final  double y;
@override final  double w;
@override final  double h;
@override final  double? quality;
@override final  double? yaw;
@override final  Float32List embedding;

/// Create a copy of DetectedFaceInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DetectedFaceInfoCopyWith<_DetectedFaceInfo> get copyWith => __$DetectedFaceInfoCopyWithImpl<_DetectedFaceInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DetectedFaceInfo&&(identical(other.x, x) || other.x == x)&&(identical(other.y, y) || other.y == y)&&(identical(other.w, w) || other.w == w)&&(identical(other.h, h) || other.h == h)&&(identical(other.quality, quality) || other.quality == quality)&&(identical(other.yaw, yaw) || other.yaw == yaw)&&const DeepCollectionEquality().equals(other.embedding, embedding));
}


@override
int get hashCode {
    return Object.hash(runtimeType,x,y,w,h,quality,yaw,const DeepCollectionEquality().hash(embedding));
}

@override
String toString() {
    return 'DetectedFaceInfo(x: $x, y: $y, w: $w, h: $h, quality: $quality, yaw: $yaw, embedding: $embedding)';
}


}

/// @nodoc
abstract mixin class _$DetectedFaceInfoCopyWith<$Res> implements $DetectedFaceInfoCopyWith<$Res> {
  factory _$DetectedFaceInfoCopyWith(_DetectedFaceInfo value, $Res Function(_DetectedFaceInfo) _then) = __$DetectedFaceInfoCopyWithImpl;
@override @useResult
$Res call({
 double x, double y, double w, double h, double? quality, double? yaw, Float32List embedding
});




}
/// @nodoc
class __$DetectedFaceInfoCopyWithImpl<$Res>
    implements _$DetectedFaceInfoCopyWith<$Res> {
  __$DetectedFaceInfoCopyWithImpl(this._self, this._then);

  final _DetectedFaceInfo _self;
  final $Res Function(_DetectedFaceInfo) _then;

/// Create a copy of DetectedFaceInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? x = null,Object? y = null,Object? w = null,Object? h = null,Object? quality = freezed,Object? yaw = freezed,Object? embedding = null,}) {
  return _then(_DetectedFaceInfo(
x: null == x ? _self.x : x // ignore: cast_nullable_to_non_nullable
as double,y: null == y ? _self.y : y // ignore: cast_nullable_to_non_nullable
as double,w: null == w ? _self.w : w // ignore: cast_nullable_to_non_nullable
as double,h: null == h ? _self.h : h // ignore: cast_nullable_to_non_nullable
as double,quality: freezed == quality ? _self.quality : quality // ignore: cast_nullable_to_non_nullable
as double?,yaw: freezed == yaw ? _self.yaw : yaw // ignore: cast_nullable_to_non_nullable
as double?,embedding: null == embedding ? _self.embedding : embedding // ignore: cast_nullable_to_non_nullable
as Float32List,
  ));
}


}

/// @nodoc
mixin _$DeviceAlbumInfo {

 String get id; String get title;
/// Create a copy of DeviceAlbumInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DeviceAlbumInfoCopyWith<DeviceAlbumInfo> get copyWith => _$DeviceAlbumInfoCopyWithImpl<DeviceAlbumInfo>(this as DeviceAlbumInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DeviceAlbumInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DeviceAlbumInfo&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.title, _this.title) || other.title == _this.title));
}


@override
int get hashCode {
  final _this = this as DeviceAlbumInfo;
  return Object.hash(runtimeType,_this.id,_this.title);
}

@override
String toString() {
  final _this = this as DeviceAlbumInfo;
  return 'DeviceAlbumInfo(id: ${_this.id}, title: ${_this.title})';
}


}

/// @nodoc
abstract mixin class $DeviceAlbumInfoCopyWith<$Res>  {
  factory $DeviceAlbumInfoCopyWith(DeviceAlbumInfo value, $Res Function(DeviceAlbumInfo) _then) = _$DeviceAlbumInfoCopyWithImpl;
@useResult
$Res call({
 String id, String title
});




}
/// @nodoc
class _$DeviceAlbumInfoCopyWithImpl<$Res>
    implements $DeviceAlbumInfoCopyWith<$Res> {
  _$DeviceAlbumInfoCopyWithImpl(this._self, this._then);

  final DeviceAlbumInfo _self;
  final $Res Function(DeviceAlbumInfo) _then;

/// Create a copy of DeviceAlbumInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? id = null,Object? title = null,}) {
  return _then(DeviceAlbumInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [DeviceAlbumInfo].
extension DeviceAlbumInfoPatterns on DeviceAlbumInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DeviceAlbumInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DeviceAlbumInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DeviceAlbumInfo value)  $default,){
final _that = this;
switch (_that) {
case _DeviceAlbumInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DeviceAlbumInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DeviceAlbumInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String id,  String title)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DeviceAlbumInfo() when $default != null:
return $default(_that.id,_that.title);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String id,  String title)  $default,) {final _that = this;
switch (_that) {
case _DeviceAlbumInfo():
return $default(_that.id,_that.title);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String id,  String title)?  $default,) {final _that = this;
switch (_that) {
case _DeviceAlbumInfo() when $default != null:
return $default(_that.id,_that.title);case _:
  return null;

}
}

}

/// @nodoc


class _DeviceAlbumInfo implements DeviceAlbumInfo {
  const _DeviceAlbumInfo({required this.id, required this.title});
  

@override final  String id;
@override final  String title;

/// Create a copy of DeviceAlbumInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DeviceAlbumInfoCopyWith<_DeviceAlbumInfo> get copyWith => __$DeviceAlbumInfoCopyWithImpl<_DeviceAlbumInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DeviceAlbumInfo&&(identical(other.id, id) || other.id == id)&&(identical(other.title, title) || other.title == title));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,title);
}

@override
String toString() {
    return 'DeviceAlbumInfo(id: $id, title: $title)';
}


}

/// @nodoc
abstract mixin class _$DeviceAlbumInfoCopyWith<$Res> implements $DeviceAlbumInfoCopyWith<$Res> {
  factory _$DeviceAlbumInfoCopyWith(_DeviceAlbumInfo value, $Res Function(_DeviceAlbumInfo) _then) = __$DeviceAlbumInfoCopyWithImpl;
@override @useResult
$Res call({
 String id, String title
});




}
/// @nodoc
class __$DeviceAlbumInfoCopyWithImpl<$Res>
    implements _$DeviceAlbumInfoCopyWith<$Res> {
  __$DeviceAlbumInfoCopyWithImpl(this._self, this._then);

  final _DeviceAlbumInfo _self;
  final $Res Function(_DeviceAlbumInfo) _then;

/// Create a copy of DeviceAlbumInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? title = null,}) {
  return _then(_DeviceAlbumInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$DeviceAssetInfo {

 String get id; String get fileName; double get createdSeconds; bool get isVideo; bool get isLivePhoto; bool get favorite; double? get latitude; double? get longitude; double? get durationSeconds; bool get hidden; String? get editedFileName;
/// Create a copy of DeviceAssetInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DeviceAssetInfoCopyWith<DeviceAssetInfo> get copyWith => _$DeviceAssetInfoCopyWithImpl<DeviceAssetInfo>(this as DeviceAssetInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DeviceAssetInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DeviceAssetInfo&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.fileName, _this.fileName) || other.fileName == _this.fileName)&&(identical(other.createdSeconds, _this.createdSeconds) || other.createdSeconds == _this.createdSeconds)&&(identical(other.isVideo, _this.isVideo) || other.isVideo == _this.isVideo)&&(identical(other.isLivePhoto, _this.isLivePhoto) || other.isLivePhoto == _this.isLivePhoto)&&(identical(other.favorite, _this.favorite) || other.favorite == _this.favorite)&&(identical(other.latitude, _this.latitude) || other.latitude == _this.latitude)&&(identical(other.longitude, _this.longitude) || other.longitude == _this.longitude)&&(identical(other.durationSeconds, _this.durationSeconds) || other.durationSeconds == _this.durationSeconds)&&(identical(other.hidden, _this.hidden) || other.hidden == _this.hidden)&&(identical(other.editedFileName, _this.editedFileName) || other.editedFileName == _this.editedFileName));
}


@override
int get hashCode {
  final _this = this as DeviceAssetInfo;
  return Object.hash(runtimeType,_this.id,_this.fileName,_this.createdSeconds,_this.isVideo,_this.isLivePhoto,_this.favorite,_this.latitude,_this.longitude,_this.durationSeconds,_this.hidden,_this.editedFileName);
}

@override
String toString() {
  final _this = this as DeviceAssetInfo;
  return 'DeviceAssetInfo(id: ${_this.id}, fileName: ${_this.fileName}, createdSeconds: ${_this.createdSeconds}, isVideo: ${_this.isVideo}, isLivePhoto: ${_this.isLivePhoto}, favorite: ${_this.favorite}, latitude: ${_this.latitude}, longitude: ${_this.longitude}, durationSeconds: ${_this.durationSeconds}, hidden: ${_this.hidden}, editedFileName: ${_this.editedFileName})';
}


}

/// @nodoc
abstract mixin class $DeviceAssetInfoCopyWith<$Res>  {
  factory $DeviceAssetInfoCopyWith(DeviceAssetInfo value, $Res Function(DeviceAssetInfo) _then) = _$DeviceAssetInfoCopyWithImpl;
@useResult
$Res call({
 String id, String fileName, double createdSeconds, bool isVideo, bool isLivePhoto, bool favorite, double? latitude, double? longitude, double? durationSeconds, bool hidden, String? editedFileName
});




}
/// @nodoc
class _$DeviceAssetInfoCopyWithImpl<$Res>
    implements $DeviceAssetInfoCopyWith<$Res> {
  _$DeviceAssetInfoCopyWithImpl(this._self, this._then);

  final DeviceAssetInfo _self;
  final $Res Function(DeviceAssetInfo) _then;

/// Create a copy of DeviceAssetInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? id = null,Object? fileName = null,Object? createdSeconds = null,Object? isVideo = null,Object? isLivePhoto = null,Object? favorite = null,Object? latitude = freezed,Object? longitude = freezed,Object? durationSeconds = freezed,Object? hidden = null,Object? editedFileName = freezed,}) {
  return _then(DeviceAssetInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,fileName: null == fileName ? _self.fileName : fileName // ignore: cast_nullable_to_non_nullable
as String,createdSeconds: null == createdSeconds ? _self.createdSeconds : createdSeconds // ignore: cast_nullable_to_non_nullable
as double,isVideo: null == isVideo ? _self.isVideo : isVideo // ignore: cast_nullable_to_non_nullable
as bool,isLivePhoto: null == isLivePhoto ? _self.isLivePhoto : isLivePhoto // ignore: cast_nullable_to_non_nullable
as bool,favorite: null == favorite ? _self.favorite : favorite // ignore: cast_nullable_to_non_nullable
as bool,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,durationSeconds: freezed == durationSeconds ? _self.durationSeconds : durationSeconds // ignore: cast_nullable_to_non_nullable
as double?,hidden: null == hidden ? _self.hidden : hidden // ignore: cast_nullable_to_non_nullable
as bool,editedFileName: freezed == editedFileName ? _self.editedFileName : editedFileName // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [DeviceAssetInfo].
extension DeviceAssetInfoPatterns on DeviceAssetInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DeviceAssetInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DeviceAssetInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DeviceAssetInfo value)  $default,){
final _that = this;
switch (_that) {
case _DeviceAssetInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DeviceAssetInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DeviceAssetInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String id,  String fileName,  double createdSeconds,  bool isVideo,  bool isLivePhoto,  bool favorite,  double? latitude,  double? longitude,  double? durationSeconds,  bool hidden,  String? editedFileName)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DeviceAssetInfo() when $default != null:
return $default(_that.id,_that.fileName,_that.createdSeconds,_that.isVideo,_that.isLivePhoto,_that.favorite,_that.latitude,_that.longitude,_that.durationSeconds,_that.hidden,_that.editedFileName);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String id,  String fileName,  double createdSeconds,  bool isVideo,  bool isLivePhoto,  bool favorite,  double? latitude,  double? longitude,  double? durationSeconds,  bool hidden,  String? editedFileName)  $default,) {final _that = this;
switch (_that) {
case _DeviceAssetInfo():
return $default(_that.id,_that.fileName,_that.createdSeconds,_that.isVideo,_that.isLivePhoto,_that.favorite,_that.latitude,_that.longitude,_that.durationSeconds,_that.hidden,_that.editedFileName);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String id,  String fileName,  double createdSeconds,  bool isVideo,  bool isLivePhoto,  bool favorite,  double? latitude,  double? longitude,  double? durationSeconds,  bool hidden,  String? editedFileName)?  $default,) {final _that = this;
switch (_that) {
case _DeviceAssetInfo() when $default != null:
return $default(_that.id,_that.fileName,_that.createdSeconds,_that.isVideo,_that.isLivePhoto,_that.favorite,_that.latitude,_that.longitude,_that.durationSeconds,_that.hidden,_that.editedFileName);case _:
  return null;

}
}

}

/// @nodoc


class _DeviceAssetInfo implements DeviceAssetInfo {
  const _DeviceAssetInfo({required this.id, required this.fileName, required this.createdSeconds, required this.isVideo, required this.isLivePhoto, required this.favorite, this.latitude, this.longitude, this.durationSeconds, required this.hidden, this.editedFileName});
  

@override final  String id;
@override final  String fileName;
@override final  double createdSeconds;
@override final  bool isVideo;
@override final  bool isLivePhoto;
@override final  bool favorite;
@override final  double? latitude;
@override final  double? longitude;
@override final  double? durationSeconds;
@override final  bool hidden;
@override final  String? editedFileName;

/// Create a copy of DeviceAssetInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DeviceAssetInfoCopyWith<_DeviceAssetInfo> get copyWith => __$DeviceAssetInfoCopyWithImpl<_DeviceAssetInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DeviceAssetInfo&&(identical(other.id, id) || other.id == id)&&(identical(other.fileName, fileName) || other.fileName == fileName)&&(identical(other.createdSeconds, createdSeconds) || other.createdSeconds == createdSeconds)&&(identical(other.isVideo, isVideo) || other.isVideo == isVideo)&&(identical(other.isLivePhoto, isLivePhoto) || other.isLivePhoto == isLivePhoto)&&(identical(other.favorite, favorite) || other.favorite == favorite)&&(identical(other.latitude, latitude) || other.latitude == latitude)&&(identical(other.longitude, longitude) || other.longitude == longitude)&&(identical(other.durationSeconds, durationSeconds) || other.durationSeconds == durationSeconds)&&(identical(other.hidden, hidden) || other.hidden == hidden)&&(identical(other.editedFileName, editedFileName) || other.editedFileName == editedFileName));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,fileName,createdSeconds,isVideo,isLivePhoto,favorite,latitude,longitude,durationSeconds,hidden,editedFileName);
}

@override
String toString() {
    return 'DeviceAssetInfo(id: $id, fileName: $fileName, createdSeconds: $createdSeconds, isVideo: $isVideo, isLivePhoto: $isLivePhoto, favorite: $favorite, latitude: $latitude, longitude: $longitude, durationSeconds: $durationSeconds, hidden: $hidden, editedFileName: $editedFileName)';
}


}

/// @nodoc
abstract mixin class _$DeviceAssetInfoCopyWith<$Res> implements $DeviceAssetInfoCopyWith<$Res> {
  factory _$DeviceAssetInfoCopyWith(_DeviceAssetInfo value, $Res Function(_DeviceAssetInfo) _then) = __$DeviceAssetInfoCopyWithImpl;
@override @useResult
$Res call({
 String id, String fileName, double createdSeconds, bool isVideo, bool isLivePhoto, bool favorite, double? latitude, double? longitude, double? durationSeconds, bool hidden, String? editedFileName
});




}
/// @nodoc
class __$DeviceAssetInfoCopyWithImpl<$Res>
    implements _$DeviceAssetInfoCopyWith<$Res> {
  __$DeviceAssetInfoCopyWithImpl(this._self, this._then);

  final _DeviceAssetInfo _self;
  final $Res Function(_DeviceAssetInfo) _then;

/// Create a copy of DeviceAssetInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? fileName = null,Object? createdSeconds = null,Object? isVideo = null,Object? isLivePhoto = null,Object? favorite = null,Object? latitude = freezed,Object? longitude = freezed,Object? durationSeconds = freezed,Object? hidden = null,Object? editedFileName = freezed,}) {
  return _then(_DeviceAssetInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,fileName: null == fileName ? _self.fileName : fileName // ignore: cast_nullable_to_non_nullable
as String,createdSeconds: null == createdSeconds ? _self.createdSeconds : createdSeconds // ignore: cast_nullable_to_non_nullable
as double,isVideo: null == isVideo ? _self.isVideo : isVideo // ignore: cast_nullable_to_non_nullable
as bool,isLivePhoto: null == isLivePhoto ? _self.isLivePhoto : isLivePhoto // ignore: cast_nullable_to_non_nullable
as bool,favorite: null == favorite ? _self.favorite : favorite // ignore: cast_nullable_to_non_nullable
as bool,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,durationSeconds: freezed == durationSeconds ? _self.durationSeconds : durationSeconds // ignore: cast_nullable_to_non_nullable
as double?,hidden: null == hidden ? _self.hidden : hidden // ignore: cast_nullable_to_non_nullable
as bool,editedFileName: freezed == editedFileName ? _self.editedFileName : editedFileName // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$DeviceAssetMatch {

 String get key; String get assetId;
/// Create a copy of DeviceAssetMatch
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DeviceAssetMatchCopyWith<DeviceAssetMatch> get copyWith => _$DeviceAssetMatchCopyWithImpl<DeviceAssetMatch>(this as DeviceAssetMatch, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DeviceAssetMatch;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DeviceAssetMatch&&(identical(other.key, _this.key) || other.key == _this.key)&&(identical(other.assetId, _this.assetId) || other.assetId == _this.assetId));
}


@override
int get hashCode {
  final _this = this as DeviceAssetMatch;
  return Object.hash(runtimeType,_this.key,_this.assetId);
}

@override
String toString() {
  final _this = this as DeviceAssetMatch;
  return 'DeviceAssetMatch(key: ${_this.key}, assetId: ${_this.assetId})';
}


}

/// @nodoc
abstract mixin class $DeviceAssetMatchCopyWith<$Res>  {
  factory $DeviceAssetMatchCopyWith(DeviceAssetMatch value, $Res Function(DeviceAssetMatch) _then) = _$DeviceAssetMatchCopyWithImpl;
@useResult
$Res call({
 String key, String assetId
});




}
/// @nodoc
class _$DeviceAssetMatchCopyWithImpl<$Res>
    implements $DeviceAssetMatchCopyWith<$Res> {
  _$DeviceAssetMatchCopyWithImpl(this._self, this._then);

  final DeviceAssetMatch _self;
  final $Res Function(DeviceAssetMatch) _then;

/// Create a copy of DeviceAssetMatch
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? key = null,Object? assetId = null,}) {
  return _then(DeviceAssetMatch(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,assetId: null == assetId ? _self.assetId : assetId // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [DeviceAssetMatch].
extension DeviceAssetMatchPatterns on DeviceAssetMatch {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DeviceAssetMatch value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DeviceAssetMatch() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DeviceAssetMatch value)  $default,){
final _that = this;
switch (_that) {
case _DeviceAssetMatch():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DeviceAssetMatch value)?  $default,){
final _that = this;
switch (_that) {
case _DeviceAssetMatch() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String key,  String assetId)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DeviceAssetMatch() when $default != null:
return $default(_that.key,_that.assetId);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String key,  String assetId)  $default,) {final _that = this;
switch (_that) {
case _DeviceAssetMatch():
return $default(_that.key,_that.assetId);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String key,  String assetId)?  $default,) {final _that = this;
switch (_that) {
case _DeviceAssetMatch() when $default != null:
return $default(_that.key,_that.assetId);case _:
  return null;

}
}

}

/// @nodoc


class _DeviceAssetMatch implements DeviceAssetMatch {
  const _DeviceAssetMatch({required this.key, required this.assetId});
  

@override final  String key;
@override final  String assetId;

/// Create a copy of DeviceAssetMatch
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DeviceAssetMatchCopyWith<_DeviceAssetMatch> get copyWith => __$DeviceAssetMatchCopyWithImpl<_DeviceAssetMatch>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DeviceAssetMatch&&(identical(other.key, key) || other.key == key)&&(identical(other.assetId, assetId) || other.assetId == assetId));
}


@override
int get hashCode {
    return Object.hash(runtimeType,key,assetId);
}

@override
String toString() {
    return 'DeviceAssetMatch(key: $key, assetId: $assetId)';
}


}

/// @nodoc
abstract mixin class _$DeviceAssetMatchCopyWith<$Res> implements $DeviceAssetMatchCopyWith<$Res> {
  factory _$DeviceAssetMatchCopyWith(_DeviceAssetMatch value, $Res Function(_DeviceAssetMatch) _then) = __$DeviceAssetMatchCopyWithImpl;
@override @useResult
$Res call({
 String key, String assetId
});




}
/// @nodoc
class __$DeviceAssetMatchCopyWithImpl<$Res>
    implements _$DeviceAssetMatchCopyWith<$Res> {
  __$DeviceAssetMatchCopyWithImpl(this._self, this._then);

  final _DeviceAssetMatch _self;
  final $Res Function(_DeviceAssetMatch) _then;

/// Create a copy of DeviceAssetMatch
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? key = null,Object? assetId = null,}) {
  return _then(_DeviceAssetMatch(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,assetId: null == assetId ? _self.assetId : assetId // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$DeviceBackupInfo {

 bool get enabled; bool get askToCleanUp; String get auth; String get status; String? get waitingReason; PlatformInt64 get found; PlatformInt64 get imported; PlatformInt64 get skipped; PlatformInt64 get failed; String? get error; List<BackupConflictInfo> get conflicts; bool get cleanUpDue; List<String> get cleanUpAssets;
/// Create a copy of DeviceBackupInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DeviceBackupInfoCopyWith<DeviceBackupInfo> get copyWith => _$DeviceBackupInfoCopyWithImpl<DeviceBackupInfo>(this as DeviceBackupInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DeviceBackupInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DeviceBackupInfo&&(identical(other.enabled, _this.enabled) || other.enabled == _this.enabled)&&(identical(other.askToCleanUp, _this.askToCleanUp) || other.askToCleanUp == _this.askToCleanUp)&&(identical(other.auth, _this.auth) || other.auth == _this.auth)&&(identical(other.status, _this.status) || other.status == _this.status)&&(identical(other.waitingReason, _this.waitingReason) || other.waitingReason == _this.waitingReason)&&(identical(other.found, _this.found) || other.found == _this.found)&&(identical(other.imported, _this.imported) || other.imported == _this.imported)&&(identical(other.skipped, _this.skipped) || other.skipped == _this.skipped)&&(identical(other.failed, _this.failed) || other.failed == _this.failed)&&(identical(other.error, _this.error) || other.error == _this.error)&&const DeepCollectionEquality().equals(other.conflicts, _this.conflicts)&&(identical(other.cleanUpDue, _this.cleanUpDue) || other.cleanUpDue == _this.cleanUpDue)&&const DeepCollectionEquality().equals(other.cleanUpAssets, _this.cleanUpAssets));
}


@override
int get hashCode {
  final _this = this as DeviceBackupInfo;
  return Object.hash(runtimeType,_this.enabled,_this.askToCleanUp,_this.auth,_this.status,_this.waitingReason,_this.found,_this.imported,_this.skipped,_this.failed,_this.error,const DeepCollectionEquality().hash(_this.conflicts),_this.cleanUpDue,const DeepCollectionEquality().hash(_this.cleanUpAssets));
}

@override
String toString() {
  final _this = this as DeviceBackupInfo;
  return 'DeviceBackupInfo(enabled: ${_this.enabled}, askToCleanUp: ${_this.askToCleanUp}, auth: ${_this.auth}, status: ${_this.status}, waitingReason: ${_this.waitingReason}, found: ${_this.found}, imported: ${_this.imported}, skipped: ${_this.skipped}, failed: ${_this.failed}, error: ${_this.error}, conflicts: ${_this.conflicts}, cleanUpDue: ${_this.cleanUpDue}, cleanUpAssets: ${_this.cleanUpAssets})';
}


}

/// @nodoc
abstract mixin class $DeviceBackupInfoCopyWith<$Res>  {
  factory $DeviceBackupInfoCopyWith(DeviceBackupInfo value, $Res Function(DeviceBackupInfo) _then) = _$DeviceBackupInfoCopyWithImpl;
@useResult
$Res call({
 bool enabled, bool askToCleanUp, String auth, String status, String? waitingReason, PlatformInt64 found, PlatformInt64 imported, PlatformInt64 skipped, PlatformInt64 failed, String? error, List<BackupConflictInfo> conflicts, bool cleanUpDue, List<String> cleanUpAssets
});




}
/// @nodoc
class _$DeviceBackupInfoCopyWithImpl<$Res>
    implements $DeviceBackupInfoCopyWith<$Res> {
  _$DeviceBackupInfoCopyWithImpl(this._self, this._then);

  final DeviceBackupInfo _self;
  final $Res Function(DeviceBackupInfo) _then;

/// Create a copy of DeviceBackupInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? enabled = null,Object? askToCleanUp = null,Object? auth = null,Object? status = null,Object? waitingReason = freezed,Object? found = null,Object? imported = null,Object? skipped = null,Object? failed = null,Object? error = freezed,Object? conflicts = null,Object? cleanUpDue = null,Object? cleanUpAssets = null,}) {
  return _then(DeviceBackupInfo(
enabled: null == enabled ? _self.enabled : enabled // ignore: cast_nullable_to_non_nullable
as bool,askToCleanUp: null == askToCleanUp ? _self.askToCleanUp : askToCleanUp // ignore: cast_nullable_to_non_nullable
as bool,auth: null == auth ? _self.auth : auth // ignore: cast_nullable_to_non_nullable
as String,status: null == status ? _self.status : status // ignore: cast_nullable_to_non_nullable
as String,waitingReason: freezed == waitingReason ? _self.waitingReason : waitingReason // ignore: cast_nullable_to_non_nullable
as String?,found: null == found ? _self.found : found // ignore: cast_nullable_to_non_nullable
as PlatformInt64,imported: null == imported ? _self.imported : imported // ignore: cast_nullable_to_non_nullable
as PlatformInt64,skipped: null == skipped ? _self.skipped : skipped // ignore: cast_nullable_to_non_nullable
as PlatformInt64,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,conflicts: null == conflicts ? _self.conflicts : conflicts // ignore: cast_nullable_to_non_nullable
as List<BackupConflictInfo>,cleanUpDue: null == cleanUpDue ? _self.cleanUpDue : cleanUpDue // ignore: cast_nullable_to_non_nullable
as bool,cleanUpAssets: null == cleanUpAssets ? _self.cleanUpAssets : cleanUpAssets // ignore: cast_nullable_to_non_nullable
as List<String>,
  ));
}

}


/// Adds pattern-matching-related methods to [DeviceBackupInfo].
extension DeviceBackupInfoPatterns on DeviceBackupInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DeviceBackupInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DeviceBackupInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DeviceBackupInfo value)  $default,){
final _that = this;
switch (_that) {
case _DeviceBackupInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DeviceBackupInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DeviceBackupInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( bool enabled,  bool askToCleanUp,  String auth,  String status,  String? waitingReason,  PlatformInt64 found,  PlatformInt64 imported,  PlatformInt64 skipped,  PlatformInt64 failed,  String? error,  List<BackupConflictInfo> conflicts,  bool cleanUpDue,  List<String> cleanUpAssets)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DeviceBackupInfo() when $default != null:
return $default(_that.enabled,_that.askToCleanUp,_that.auth,_that.status,_that.waitingReason,_that.found,_that.imported,_that.skipped,_that.failed,_that.error,_that.conflicts,_that.cleanUpDue,_that.cleanUpAssets);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( bool enabled,  bool askToCleanUp,  String auth,  String status,  String? waitingReason,  PlatformInt64 found,  PlatformInt64 imported,  PlatformInt64 skipped,  PlatformInt64 failed,  String? error,  List<BackupConflictInfo> conflicts,  bool cleanUpDue,  List<String> cleanUpAssets)  $default,) {final _that = this;
switch (_that) {
case _DeviceBackupInfo():
return $default(_that.enabled,_that.askToCleanUp,_that.auth,_that.status,_that.waitingReason,_that.found,_that.imported,_that.skipped,_that.failed,_that.error,_that.conflicts,_that.cleanUpDue,_that.cleanUpAssets);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( bool enabled,  bool askToCleanUp,  String auth,  String status,  String? waitingReason,  PlatformInt64 found,  PlatformInt64 imported,  PlatformInt64 skipped,  PlatformInt64 failed,  String? error,  List<BackupConflictInfo> conflicts,  bool cleanUpDue,  List<String> cleanUpAssets)?  $default,) {final _that = this;
switch (_that) {
case _DeviceBackupInfo() when $default != null:
return $default(_that.enabled,_that.askToCleanUp,_that.auth,_that.status,_that.waitingReason,_that.found,_that.imported,_that.skipped,_that.failed,_that.error,_that.conflicts,_that.cleanUpDue,_that.cleanUpAssets);case _:
  return null;

}
}

}

/// @nodoc


class _DeviceBackupInfo implements DeviceBackupInfo {
  const _DeviceBackupInfo({required this.enabled, required this.askToCleanUp, required this.auth, required this.status, this.waitingReason, required this.found, required this.imported, required this.skipped, required this.failed, this.error, required  List<BackupConflictInfo> conflicts, required this.cleanUpDue, required  List<String> cleanUpAssets}): _conflicts = conflicts,_cleanUpAssets = cleanUpAssets;
  

@override final  bool enabled;
@override final  bool askToCleanUp;
@override final  String auth;
@override final  String status;
@override final  String? waitingReason;
@override final  PlatformInt64 found;
@override final  PlatformInt64 imported;
@override final  PlatformInt64 skipped;
@override final  PlatformInt64 failed;
@override final  String? error;
 final  List<BackupConflictInfo> _conflicts;
@override List<BackupConflictInfo> get conflicts {
  if (_conflicts is EqualUnmodifiableListView) return _conflicts;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_conflicts);
}

@override final  bool cleanUpDue;
 final  List<String> _cleanUpAssets;
@override List<String> get cleanUpAssets {
  if (_cleanUpAssets is EqualUnmodifiableListView) return _cleanUpAssets;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_cleanUpAssets);
}


/// Create a copy of DeviceBackupInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DeviceBackupInfoCopyWith<_DeviceBackupInfo> get copyWith => __$DeviceBackupInfoCopyWithImpl<_DeviceBackupInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DeviceBackupInfo&&(identical(other.enabled, enabled) || other.enabled == enabled)&&(identical(other.askToCleanUp, askToCleanUp) || other.askToCleanUp == askToCleanUp)&&(identical(other.auth, auth) || other.auth == auth)&&(identical(other.status, status) || other.status == status)&&(identical(other.waitingReason, waitingReason) || other.waitingReason == waitingReason)&&(identical(other.found, found) || other.found == found)&&(identical(other.imported, imported) || other.imported == imported)&&(identical(other.skipped, skipped) || other.skipped == skipped)&&(identical(other.failed, failed) || other.failed == failed)&&(identical(other.error, error) || other.error == error)&&const DeepCollectionEquality().equals(other.conflicts, _conflicts)&&(identical(other.cleanUpDue, cleanUpDue) || other.cleanUpDue == cleanUpDue)&&const DeepCollectionEquality().equals(other.cleanUpAssets, _cleanUpAssets));
}


@override
int get hashCode {
    return Object.hash(runtimeType,enabled,askToCleanUp,auth,status,waitingReason,found,imported,skipped,failed,error,const DeepCollectionEquality().hash(_conflicts),cleanUpDue,const DeepCollectionEquality().hash(_cleanUpAssets));
}

@override
String toString() {
    return 'DeviceBackupInfo(enabled: $enabled, askToCleanUp: $askToCleanUp, auth: $auth, status: $status, waitingReason: $waitingReason, found: $found, imported: $imported, skipped: $skipped, failed: $failed, error: $error, conflicts: $conflicts, cleanUpDue: $cleanUpDue, cleanUpAssets: $cleanUpAssets)';
}


}

/// @nodoc
abstract mixin class _$DeviceBackupInfoCopyWith<$Res> implements $DeviceBackupInfoCopyWith<$Res> {
  factory _$DeviceBackupInfoCopyWith(_DeviceBackupInfo value, $Res Function(_DeviceBackupInfo) _then) = __$DeviceBackupInfoCopyWithImpl;
@override @useResult
$Res call({
 bool enabled, bool askToCleanUp, String auth, String status, String? waitingReason, PlatformInt64 found, PlatformInt64 imported, PlatformInt64 skipped, PlatformInt64 failed, String? error, List<BackupConflictInfo> conflicts, bool cleanUpDue, List<String> cleanUpAssets
});




}
/// @nodoc
class __$DeviceBackupInfoCopyWithImpl<$Res>
    implements _$DeviceBackupInfoCopyWith<$Res> {
  __$DeviceBackupInfoCopyWithImpl(this._self, this._then);

  final _DeviceBackupInfo _self;
  final $Res Function(_DeviceBackupInfo) _then;

/// Create a copy of DeviceBackupInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? enabled = null,Object? askToCleanUp = null,Object? auth = null,Object? status = null,Object? waitingReason = freezed,Object? found = null,Object? imported = null,Object? skipped = null,Object? failed = null,Object? error = freezed,Object? conflicts = null,Object? cleanUpDue = null,Object? cleanUpAssets = null,}) {
  return _then(_DeviceBackupInfo(
enabled: null == enabled ? _self.enabled : enabled // ignore: cast_nullable_to_non_nullable
as bool,askToCleanUp: null == askToCleanUp ? _self.askToCleanUp : askToCleanUp // ignore: cast_nullable_to_non_nullable
as bool,auth: null == auth ? _self.auth : auth // ignore: cast_nullable_to_non_nullable
as String,status: null == status ? _self.status : status // ignore: cast_nullable_to_non_nullable
as String,waitingReason: freezed == waitingReason ? _self.waitingReason : waitingReason // ignore: cast_nullable_to_non_nullable
as String?,found: null == found ? _self.found : found // ignore: cast_nullable_to_non_nullable
as PlatformInt64,imported: null == imported ? _self.imported : imported // ignore: cast_nullable_to_non_nullable
as PlatformInt64,skipped: null == skipped ? _self.skipped : skipped // ignore: cast_nullable_to_non_nullable
as PlatformInt64,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,conflicts: null == conflicts ? _self._conflicts : conflicts // ignore: cast_nullable_to_non_nullable
as List<BackupConflictInfo>,cleanUpDue: null == cleanUpDue ? _self.cleanUpDue : cleanUpDue // ignore: cast_nullable_to_non_nullable
as bool,cleanUpAssets: null == cleanUpAssets ? _self._cleanUpAssets : cleanUpAssets // ignore: cast_nullable_to_non_nullable
as List<String>,
  ));
}


}

/// @nodoc
mixin _$DeviceSettingsInfo {

 bool get pauseSyncOnHotspot; bool get showHiddenLibrary; bool get disableHdr; bool get showStackSuggestions; PlatformInt64 get previewCacheLimit; bool get uploadOnlyOnWifi; bool get conserveOnBattery; bool get mirrorFromDevice; bool get mirrorBackground; bool get welcomedPhotos; bool get welcomedFiles; bool get warnAboutArchives; bool get filesLocation;
/// Create a copy of DeviceSettingsInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DeviceSettingsInfoCopyWith<DeviceSettingsInfo> get copyWith => _$DeviceSettingsInfoCopyWithImpl<DeviceSettingsInfo>(this as DeviceSettingsInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DeviceSettingsInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DeviceSettingsInfo&&(identical(other.pauseSyncOnHotspot, _this.pauseSyncOnHotspot) || other.pauseSyncOnHotspot == _this.pauseSyncOnHotspot)&&(identical(other.showHiddenLibrary, _this.showHiddenLibrary) || other.showHiddenLibrary == _this.showHiddenLibrary)&&(identical(other.disableHdr, _this.disableHdr) || other.disableHdr == _this.disableHdr)&&(identical(other.showStackSuggestions, _this.showStackSuggestions) || other.showStackSuggestions == _this.showStackSuggestions)&&(identical(other.previewCacheLimit, _this.previewCacheLimit) || other.previewCacheLimit == _this.previewCacheLimit)&&(identical(other.uploadOnlyOnWifi, _this.uploadOnlyOnWifi) || other.uploadOnlyOnWifi == _this.uploadOnlyOnWifi)&&(identical(other.conserveOnBattery, _this.conserveOnBattery) || other.conserveOnBattery == _this.conserveOnBattery)&&(identical(other.mirrorFromDevice, _this.mirrorFromDevice) || other.mirrorFromDevice == _this.mirrorFromDevice)&&(identical(other.mirrorBackground, _this.mirrorBackground) || other.mirrorBackground == _this.mirrorBackground)&&(identical(other.welcomedPhotos, _this.welcomedPhotos) || other.welcomedPhotos == _this.welcomedPhotos)&&(identical(other.welcomedFiles, _this.welcomedFiles) || other.welcomedFiles == _this.welcomedFiles)&&(identical(other.warnAboutArchives, _this.warnAboutArchives) || other.warnAboutArchives == _this.warnAboutArchives)&&(identical(other.filesLocation, _this.filesLocation) || other.filesLocation == _this.filesLocation));
}


@override
int get hashCode {
  final _this = this as DeviceSettingsInfo;
  return Object.hash(runtimeType,_this.pauseSyncOnHotspot,_this.showHiddenLibrary,_this.disableHdr,_this.showStackSuggestions,_this.previewCacheLimit,_this.uploadOnlyOnWifi,_this.conserveOnBattery,_this.mirrorFromDevice,_this.mirrorBackground,_this.welcomedPhotos,_this.welcomedFiles,_this.warnAboutArchives,_this.filesLocation);
}

@override
String toString() {
  final _this = this as DeviceSettingsInfo;
  return 'DeviceSettingsInfo(pauseSyncOnHotspot: ${_this.pauseSyncOnHotspot}, showHiddenLibrary: ${_this.showHiddenLibrary}, disableHdr: ${_this.disableHdr}, showStackSuggestions: ${_this.showStackSuggestions}, previewCacheLimit: ${_this.previewCacheLimit}, uploadOnlyOnWifi: ${_this.uploadOnlyOnWifi}, conserveOnBattery: ${_this.conserveOnBattery}, mirrorFromDevice: ${_this.mirrorFromDevice}, mirrorBackground: ${_this.mirrorBackground}, welcomedPhotos: ${_this.welcomedPhotos}, welcomedFiles: ${_this.welcomedFiles}, warnAboutArchives: ${_this.warnAboutArchives}, filesLocation: ${_this.filesLocation})';
}


}

/// @nodoc
abstract mixin class $DeviceSettingsInfoCopyWith<$Res>  {
  factory $DeviceSettingsInfoCopyWith(DeviceSettingsInfo value, $Res Function(DeviceSettingsInfo) _then) = _$DeviceSettingsInfoCopyWithImpl;
@useResult
$Res call({
 bool pauseSyncOnHotspot, bool showHiddenLibrary, bool disableHdr, bool showStackSuggestions, PlatformInt64 previewCacheLimit, bool uploadOnlyOnWifi, bool conserveOnBattery, bool mirrorFromDevice, bool mirrorBackground, bool welcomedPhotos, bool welcomedFiles, bool warnAboutArchives, bool filesLocation
});




}
/// @nodoc
class _$DeviceSettingsInfoCopyWithImpl<$Res>
    implements $DeviceSettingsInfoCopyWith<$Res> {
  _$DeviceSettingsInfoCopyWithImpl(this._self, this._then);

  final DeviceSettingsInfo _self;
  final $Res Function(DeviceSettingsInfo) _then;

/// Create a copy of DeviceSettingsInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? pauseSyncOnHotspot = null,Object? showHiddenLibrary = null,Object? disableHdr = null,Object? showStackSuggestions = null,Object? previewCacheLimit = null,Object? uploadOnlyOnWifi = null,Object? conserveOnBattery = null,Object? mirrorFromDevice = null,Object? mirrorBackground = null,Object? welcomedPhotos = null,Object? welcomedFiles = null,Object? warnAboutArchives = null,Object? filesLocation = null,}) {
  return _then(DeviceSettingsInfo(
pauseSyncOnHotspot: null == pauseSyncOnHotspot ? _self.pauseSyncOnHotspot : pauseSyncOnHotspot // ignore: cast_nullable_to_non_nullable
as bool,showHiddenLibrary: null == showHiddenLibrary ? _self.showHiddenLibrary : showHiddenLibrary // ignore: cast_nullable_to_non_nullable
as bool,disableHdr: null == disableHdr ? _self.disableHdr : disableHdr // ignore: cast_nullable_to_non_nullable
as bool,showStackSuggestions: null == showStackSuggestions ? _self.showStackSuggestions : showStackSuggestions // ignore: cast_nullable_to_non_nullable
as bool,previewCacheLimit: null == previewCacheLimit ? _self.previewCacheLimit : previewCacheLimit // ignore: cast_nullable_to_non_nullable
as PlatformInt64,uploadOnlyOnWifi: null == uploadOnlyOnWifi ? _self.uploadOnlyOnWifi : uploadOnlyOnWifi // ignore: cast_nullable_to_non_nullable
as bool,conserveOnBattery: null == conserveOnBattery ? _self.conserveOnBattery : conserveOnBattery // ignore: cast_nullable_to_non_nullable
as bool,mirrorFromDevice: null == mirrorFromDevice ? _self.mirrorFromDevice : mirrorFromDevice // ignore: cast_nullable_to_non_nullable
as bool,mirrorBackground: null == mirrorBackground ? _self.mirrorBackground : mirrorBackground // ignore: cast_nullable_to_non_nullable
as bool,welcomedPhotos: null == welcomedPhotos ? _self.welcomedPhotos : welcomedPhotos // ignore: cast_nullable_to_non_nullable
as bool,welcomedFiles: null == welcomedFiles ? _self.welcomedFiles : welcomedFiles // ignore: cast_nullable_to_non_nullable
as bool,warnAboutArchives: null == warnAboutArchives ? _self.warnAboutArchives : warnAboutArchives // ignore: cast_nullable_to_non_nullable
as bool,filesLocation: null == filesLocation ? _self.filesLocation : filesLocation // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [DeviceSettingsInfo].
extension DeviceSettingsInfoPatterns on DeviceSettingsInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DeviceSettingsInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DeviceSettingsInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DeviceSettingsInfo value)  $default,){
final _that = this;
switch (_that) {
case _DeviceSettingsInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DeviceSettingsInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DeviceSettingsInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( bool pauseSyncOnHotspot,  bool showHiddenLibrary,  bool disableHdr,  bool showStackSuggestions,  PlatformInt64 previewCacheLimit,  bool uploadOnlyOnWifi,  bool conserveOnBattery,  bool mirrorFromDevice,  bool mirrorBackground,  bool welcomedPhotos,  bool welcomedFiles,  bool warnAboutArchives,  bool filesLocation)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DeviceSettingsInfo() when $default != null:
return $default(_that.pauseSyncOnHotspot,_that.showHiddenLibrary,_that.disableHdr,_that.showStackSuggestions,_that.previewCacheLimit,_that.uploadOnlyOnWifi,_that.conserveOnBattery,_that.mirrorFromDevice,_that.mirrorBackground,_that.welcomedPhotos,_that.welcomedFiles,_that.warnAboutArchives,_that.filesLocation);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( bool pauseSyncOnHotspot,  bool showHiddenLibrary,  bool disableHdr,  bool showStackSuggestions,  PlatformInt64 previewCacheLimit,  bool uploadOnlyOnWifi,  bool conserveOnBattery,  bool mirrorFromDevice,  bool mirrorBackground,  bool welcomedPhotos,  bool welcomedFiles,  bool warnAboutArchives,  bool filesLocation)  $default,) {final _that = this;
switch (_that) {
case _DeviceSettingsInfo():
return $default(_that.pauseSyncOnHotspot,_that.showHiddenLibrary,_that.disableHdr,_that.showStackSuggestions,_that.previewCacheLimit,_that.uploadOnlyOnWifi,_that.conserveOnBattery,_that.mirrorFromDevice,_that.mirrorBackground,_that.welcomedPhotos,_that.welcomedFiles,_that.warnAboutArchives,_that.filesLocation);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( bool pauseSyncOnHotspot,  bool showHiddenLibrary,  bool disableHdr,  bool showStackSuggestions,  PlatformInt64 previewCacheLimit,  bool uploadOnlyOnWifi,  bool conserveOnBattery,  bool mirrorFromDevice,  bool mirrorBackground,  bool welcomedPhotos,  bool welcomedFiles,  bool warnAboutArchives,  bool filesLocation)?  $default,) {final _that = this;
switch (_that) {
case _DeviceSettingsInfo() when $default != null:
return $default(_that.pauseSyncOnHotspot,_that.showHiddenLibrary,_that.disableHdr,_that.showStackSuggestions,_that.previewCacheLimit,_that.uploadOnlyOnWifi,_that.conserveOnBattery,_that.mirrorFromDevice,_that.mirrorBackground,_that.welcomedPhotos,_that.welcomedFiles,_that.warnAboutArchives,_that.filesLocation);case _:
  return null;

}
}

}

/// @nodoc


class _DeviceSettingsInfo implements DeviceSettingsInfo {
  const _DeviceSettingsInfo({required this.pauseSyncOnHotspot, required this.showHiddenLibrary, required this.disableHdr, required this.showStackSuggestions, required this.previewCacheLimit, required this.uploadOnlyOnWifi, required this.conserveOnBattery, required this.mirrorFromDevice, required this.mirrorBackground, required this.welcomedPhotos, required this.welcomedFiles, required this.warnAboutArchives, required this.filesLocation});
  

@override final  bool pauseSyncOnHotspot;
@override final  bool showHiddenLibrary;
@override final  bool disableHdr;
@override final  bool showStackSuggestions;
@override final  PlatformInt64 previewCacheLimit;
@override final  bool uploadOnlyOnWifi;
@override final  bool conserveOnBattery;
@override final  bool mirrorFromDevice;
@override final  bool mirrorBackground;
@override final  bool welcomedPhotos;
@override final  bool welcomedFiles;
@override final  bool warnAboutArchives;
@override final  bool filesLocation;

/// Create a copy of DeviceSettingsInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DeviceSettingsInfoCopyWith<_DeviceSettingsInfo> get copyWith => __$DeviceSettingsInfoCopyWithImpl<_DeviceSettingsInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DeviceSettingsInfo&&(identical(other.pauseSyncOnHotspot, pauseSyncOnHotspot) || other.pauseSyncOnHotspot == pauseSyncOnHotspot)&&(identical(other.showHiddenLibrary, showHiddenLibrary) || other.showHiddenLibrary == showHiddenLibrary)&&(identical(other.disableHdr, disableHdr) || other.disableHdr == disableHdr)&&(identical(other.showStackSuggestions, showStackSuggestions) || other.showStackSuggestions == showStackSuggestions)&&(identical(other.previewCacheLimit, previewCacheLimit) || other.previewCacheLimit == previewCacheLimit)&&(identical(other.uploadOnlyOnWifi, uploadOnlyOnWifi) || other.uploadOnlyOnWifi == uploadOnlyOnWifi)&&(identical(other.conserveOnBattery, conserveOnBattery) || other.conserveOnBattery == conserveOnBattery)&&(identical(other.mirrorFromDevice, mirrorFromDevice) || other.mirrorFromDevice == mirrorFromDevice)&&(identical(other.mirrorBackground, mirrorBackground) || other.mirrorBackground == mirrorBackground)&&(identical(other.welcomedPhotos, welcomedPhotos) || other.welcomedPhotos == welcomedPhotos)&&(identical(other.welcomedFiles, welcomedFiles) || other.welcomedFiles == welcomedFiles)&&(identical(other.warnAboutArchives, warnAboutArchives) || other.warnAboutArchives == warnAboutArchives)&&(identical(other.filesLocation, filesLocation) || other.filesLocation == filesLocation));
}


@override
int get hashCode {
    return Object.hash(runtimeType,pauseSyncOnHotspot,showHiddenLibrary,disableHdr,showStackSuggestions,previewCacheLimit,uploadOnlyOnWifi,conserveOnBattery,mirrorFromDevice,mirrorBackground,welcomedPhotos,welcomedFiles,warnAboutArchives,filesLocation);
}

@override
String toString() {
    return 'DeviceSettingsInfo(pauseSyncOnHotspot: $pauseSyncOnHotspot, showHiddenLibrary: $showHiddenLibrary, disableHdr: $disableHdr, showStackSuggestions: $showStackSuggestions, previewCacheLimit: $previewCacheLimit, uploadOnlyOnWifi: $uploadOnlyOnWifi, conserveOnBattery: $conserveOnBattery, mirrorFromDevice: $mirrorFromDevice, mirrorBackground: $mirrorBackground, welcomedPhotos: $welcomedPhotos, welcomedFiles: $welcomedFiles, warnAboutArchives: $warnAboutArchives, filesLocation: $filesLocation)';
}


}

/// @nodoc
abstract mixin class _$DeviceSettingsInfoCopyWith<$Res> implements $DeviceSettingsInfoCopyWith<$Res> {
  factory _$DeviceSettingsInfoCopyWith(_DeviceSettingsInfo value, $Res Function(_DeviceSettingsInfo) _then) = __$DeviceSettingsInfoCopyWithImpl;
@override @useResult
$Res call({
 bool pauseSyncOnHotspot, bool showHiddenLibrary, bool disableHdr, bool showStackSuggestions, PlatformInt64 previewCacheLimit, bool uploadOnlyOnWifi, bool conserveOnBattery, bool mirrorFromDevice, bool mirrorBackground, bool welcomedPhotos, bool welcomedFiles, bool warnAboutArchives, bool filesLocation
});




}
/// @nodoc
class __$DeviceSettingsInfoCopyWithImpl<$Res>
    implements _$DeviceSettingsInfoCopyWith<$Res> {
  __$DeviceSettingsInfoCopyWithImpl(this._self, this._then);

  final _DeviceSettingsInfo _self;
  final $Res Function(_DeviceSettingsInfo) _then;

/// Create a copy of DeviceSettingsInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? pauseSyncOnHotspot = null,Object? showHiddenLibrary = null,Object? disableHdr = null,Object? showStackSuggestions = null,Object? previewCacheLimit = null,Object? uploadOnlyOnWifi = null,Object? conserveOnBattery = null,Object? mirrorFromDevice = null,Object? mirrorBackground = null,Object? welcomedPhotos = null,Object? welcomedFiles = null,Object? warnAboutArchives = null,Object? filesLocation = null,}) {
  return _then(_DeviceSettingsInfo(
pauseSyncOnHotspot: null == pauseSyncOnHotspot ? _self.pauseSyncOnHotspot : pauseSyncOnHotspot // ignore: cast_nullable_to_non_nullable
as bool,showHiddenLibrary: null == showHiddenLibrary ? _self.showHiddenLibrary : showHiddenLibrary // ignore: cast_nullable_to_non_nullable
as bool,disableHdr: null == disableHdr ? _self.disableHdr : disableHdr // ignore: cast_nullable_to_non_nullable
as bool,showStackSuggestions: null == showStackSuggestions ? _self.showStackSuggestions : showStackSuggestions // ignore: cast_nullable_to_non_nullable
as bool,previewCacheLimit: null == previewCacheLimit ? _self.previewCacheLimit : previewCacheLimit // ignore: cast_nullable_to_non_nullable
as PlatformInt64,uploadOnlyOnWifi: null == uploadOnlyOnWifi ? _self.uploadOnlyOnWifi : uploadOnlyOnWifi // ignore: cast_nullable_to_non_nullable
as bool,conserveOnBattery: null == conserveOnBattery ? _self.conserveOnBattery : conserveOnBattery // ignore: cast_nullable_to_non_nullable
as bool,mirrorFromDevice: null == mirrorFromDevice ? _self.mirrorFromDevice : mirrorFromDevice // ignore: cast_nullable_to_non_nullable
as bool,mirrorBackground: null == mirrorBackground ? _self.mirrorBackground : mirrorBackground // ignore: cast_nullable_to_non_nullable
as bool,welcomedPhotos: null == welcomedPhotos ? _self.welcomedPhotos : welcomedPhotos // ignore: cast_nullable_to_non_nullable
as bool,welcomedFiles: null == welcomedFiles ? _self.welcomedFiles : welcomedFiles // ignore: cast_nullable_to_non_nullable
as bool,warnAboutArchives: null == warnAboutArchives ? _self.warnAboutArchives : warnAboutArchives // ignore: cast_nullable_to_non_nullable
as bool,filesLocation: null == filesLocation ? _self.filesLocation : filesLocation // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$DuplicateFindingInfo {

 DuplicateFindingKind get kind; DuplicateBasis get basis;
/// Create a copy of DuplicateFindingInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicateFindingInfoCopyWith<DuplicateFindingInfo> get copyWith => _$DuplicateFindingInfoCopyWithImpl<DuplicateFindingInfo>(this as DuplicateFindingInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicateFindingInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicateFindingInfo&&(identical(other.kind, _this.kind) || other.kind == _this.kind)&&(identical(other.basis, _this.basis) || other.basis == _this.basis));
}


@override
int get hashCode {
  final _this = this as DuplicateFindingInfo;
  return Object.hash(runtimeType,_this.kind,_this.basis);
}

@override
String toString() {
  final _this = this as DuplicateFindingInfo;
  return 'DuplicateFindingInfo(kind: ${_this.kind}, basis: ${_this.basis})';
}


}

/// @nodoc
abstract mixin class $DuplicateFindingInfoCopyWith<$Res>  {
  factory $DuplicateFindingInfoCopyWith(DuplicateFindingInfo value, $Res Function(DuplicateFindingInfo) _then) = _$DuplicateFindingInfoCopyWithImpl;
@useResult
$Res call({
 DuplicateFindingKind kind, DuplicateBasis basis
});




}
/// @nodoc
class _$DuplicateFindingInfoCopyWithImpl<$Res>
    implements $DuplicateFindingInfoCopyWith<$Res> {
  _$DuplicateFindingInfoCopyWithImpl(this._self, this._then);

  final DuplicateFindingInfo _self;
  final $Res Function(DuplicateFindingInfo) _then;

/// Create a copy of DuplicateFindingInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? kind = null,Object? basis = null,}) {
  return _then(DuplicateFindingInfo(
kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as DuplicateFindingKind,basis: null == basis ? _self.basis : basis // ignore: cast_nullable_to_non_nullable
as DuplicateBasis,
  ));
}

}


/// Adds pattern-matching-related methods to [DuplicateFindingInfo].
extension DuplicateFindingInfoPatterns on DuplicateFindingInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicateFindingInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicateFindingInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicateFindingInfo value)  $default,){
final _that = this;
switch (_that) {
case _DuplicateFindingInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicateFindingInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicateFindingInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( DuplicateFindingKind kind,  DuplicateBasis basis)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicateFindingInfo() when $default != null:
return $default(_that.kind,_that.basis);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( DuplicateFindingKind kind,  DuplicateBasis basis)  $default,) {final _that = this;
switch (_that) {
case _DuplicateFindingInfo():
return $default(_that.kind,_that.basis);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( DuplicateFindingKind kind,  DuplicateBasis basis)?  $default,) {final _that = this;
switch (_that) {
case _DuplicateFindingInfo() when $default != null:
return $default(_that.kind,_that.basis);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicateFindingInfo implements DuplicateFindingInfo {
  const _DuplicateFindingInfo({required this.kind, required this.basis});
  

@override final  DuplicateFindingKind kind;
@override final  DuplicateBasis basis;

/// Create a copy of DuplicateFindingInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicateFindingInfoCopyWith<_DuplicateFindingInfo> get copyWith => __$DuplicateFindingInfoCopyWithImpl<_DuplicateFindingInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicateFindingInfo&&(identical(other.kind, kind) || other.kind == kind)&&(identical(other.basis, basis) || other.basis == basis));
}


@override
int get hashCode {
    return Object.hash(runtimeType,kind,basis);
}

@override
String toString() {
    return 'DuplicateFindingInfo(kind: $kind, basis: $basis)';
}


}

/// @nodoc
abstract mixin class _$DuplicateFindingInfoCopyWith<$Res> implements $DuplicateFindingInfoCopyWith<$Res> {
  factory _$DuplicateFindingInfoCopyWith(_DuplicateFindingInfo value, $Res Function(_DuplicateFindingInfo) _then) = __$DuplicateFindingInfoCopyWithImpl;
@override @useResult
$Res call({
 DuplicateFindingKind kind, DuplicateBasis basis
});




}
/// @nodoc
class __$DuplicateFindingInfoCopyWithImpl<$Res>
    implements _$DuplicateFindingInfoCopyWith<$Res> {
  __$DuplicateFindingInfoCopyWithImpl(this._self, this._then);

  final _DuplicateFindingInfo _self;
  final $Res Function(_DuplicateFindingInfo) _then;

/// Create a copy of DuplicateFindingInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? kind = null,Object? basis = null,}) {
  return _then(_DuplicateFindingInfo(
kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as DuplicateFindingKind,basis: null == basis ? _self.basis : basis // ignore: cast_nullable_to_non_nullable
as DuplicateBasis,
  ));
}


}

/// @nodoc
mixin _$DuplicateGroupInfo {

 String get key; String get kind; List<DuplicateMemberInfo> get members; DuplicateVerdictKind get verdict; List<DuplicateFindingInfo> get keeperFindings; bool get unchecked; PlatformInt64 get freedBytes;
/// Create a copy of DuplicateGroupInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicateGroupInfoCopyWith<DuplicateGroupInfo> get copyWith => _$DuplicateGroupInfoCopyWithImpl<DuplicateGroupInfo>(this as DuplicateGroupInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicateGroupInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicateGroupInfo&&(identical(other.key, _this.key) || other.key == _this.key)&&(identical(other.kind, _this.kind) || other.kind == _this.kind)&&const DeepCollectionEquality().equals(other.members, _this.members)&&(identical(other.verdict, _this.verdict) || other.verdict == _this.verdict)&&const DeepCollectionEquality().equals(other.keeperFindings, _this.keeperFindings)&&(identical(other.unchecked, _this.unchecked) || other.unchecked == _this.unchecked)&&(identical(other.freedBytes, _this.freedBytes) || other.freedBytes == _this.freedBytes));
}


@override
int get hashCode {
  final _this = this as DuplicateGroupInfo;
  return Object.hash(runtimeType,_this.key,_this.kind,const DeepCollectionEquality().hash(_this.members),_this.verdict,const DeepCollectionEquality().hash(_this.keeperFindings),_this.unchecked,_this.freedBytes);
}

@override
String toString() {
  final _this = this as DuplicateGroupInfo;
  return 'DuplicateGroupInfo(key: ${_this.key}, kind: ${_this.kind}, members: ${_this.members}, verdict: ${_this.verdict}, keeperFindings: ${_this.keeperFindings}, unchecked: ${_this.unchecked}, freedBytes: ${_this.freedBytes})';
}


}

/// @nodoc
abstract mixin class $DuplicateGroupInfoCopyWith<$Res>  {
  factory $DuplicateGroupInfoCopyWith(DuplicateGroupInfo value, $Res Function(DuplicateGroupInfo) _then) = _$DuplicateGroupInfoCopyWithImpl;
@useResult
$Res call({
 String key, String kind, List<DuplicateMemberInfo> members, DuplicateVerdictKind verdict, List<DuplicateFindingInfo> keeperFindings, bool unchecked, PlatformInt64 freedBytes
});




}
/// @nodoc
class _$DuplicateGroupInfoCopyWithImpl<$Res>
    implements $DuplicateGroupInfoCopyWith<$Res> {
  _$DuplicateGroupInfoCopyWithImpl(this._self, this._then);

  final DuplicateGroupInfo _self;
  final $Res Function(DuplicateGroupInfo) _then;

/// Create a copy of DuplicateGroupInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? key = null,Object? kind = null,Object? members = null,Object? verdict = null,Object? keeperFindings = null,Object? unchecked = null,Object? freedBytes = null,}) {
  return _then(DuplicateGroupInfo(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,members: null == members ? _self.members : members // ignore: cast_nullable_to_non_nullable
as List<DuplicateMemberInfo>,verdict: null == verdict ? _self.verdict : verdict // ignore: cast_nullable_to_non_nullable
as DuplicateVerdictKind,keeperFindings: null == keeperFindings ? _self.keeperFindings : keeperFindings // ignore: cast_nullable_to_non_nullable
as List<DuplicateFindingInfo>,unchecked: null == unchecked ? _self.unchecked : unchecked // ignore: cast_nullable_to_non_nullable
as bool,freedBytes: null == freedBytes ? _self.freedBytes : freedBytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [DuplicateGroupInfo].
extension DuplicateGroupInfoPatterns on DuplicateGroupInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicateGroupInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicateGroupInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicateGroupInfo value)  $default,){
final _that = this;
switch (_that) {
case _DuplicateGroupInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicateGroupInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicateGroupInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String key,  String kind,  List<DuplicateMemberInfo> members,  DuplicateVerdictKind verdict,  List<DuplicateFindingInfo> keeperFindings,  bool unchecked,  PlatformInt64 freedBytes)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicateGroupInfo() when $default != null:
return $default(_that.key,_that.kind,_that.members,_that.verdict,_that.keeperFindings,_that.unchecked,_that.freedBytes);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String key,  String kind,  List<DuplicateMemberInfo> members,  DuplicateVerdictKind verdict,  List<DuplicateFindingInfo> keeperFindings,  bool unchecked,  PlatformInt64 freedBytes)  $default,) {final _that = this;
switch (_that) {
case _DuplicateGroupInfo():
return $default(_that.key,_that.kind,_that.members,_that.verdict,_that.keeperFindings,_that.unchecked,_that.freedBytes);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String key,  String kind,  List<DuplicateMemberInfo> members,  DuplicateVerdictKind verdict,  List<DuplicateFindingInfo> keeperFindings,  bool unchecked,  PlatformInt64 freedBytes)?  $default,) {final _that = this;
switch (_that) {
case _DuplicateGroupInfo() when $default != null:
return $default(_that.key,_that.kind,_that.members,_that.verdict,_that.keeperFindings,_that.unchecked,_that.freedBytes);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicateGroupInfo implements DuplicateGroupInfo {
  const _DuplicateGroupInfo({required this.key, required this.kind, required  List<DuplicateMemberInfo> members, required this.verdict, required  List<DuplicateFindingInfo> keeperFindings, required this.unchecked, required this.freedBytes}): _members = members,_keeperFindings = keeperFindings;
  

@override final  String key;
@override final  String kind;
 final  List<DuplicateMemberInfo> _members;
@override List<DuplicateMemberInfo> get members {
  if (_members is EqualUnmodifiableListView) return _members;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_members);
}

@override final  DuplicateVerdictKind verdict;
 final  List<DuplicateFindingInfo> _keeperFindings;
@override List<DuplicateFindingInfo> get keeperFindings {
  if (_keeperFindings is EqualUnmodifiableListView) return _keeperFindings;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_keeperFindings);
}

@override final  bool unchecked;
@override final  PlatformInt64 freedBytes;

/// Create a copy of DuplicateGroupInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicateGroupInfoCopyWith<_DuplicateGroupInfo> get copyWith => __$DuplicateGroupInfoCopyWithImpl<_DuplicateGroupInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicateGroupInfo&&(identical(other.key, key) || other.key == key)&&(identical(other.kind, kind) || other.kind == kind)&&const DeepCollectionEquality().equals(other.members, _members)&&(identical(other.verdict, verdict) || other.verdict == verdict)&&const DeepCollectionEquality().equals(other.keeperFindings, _keeperFindings)&&(identical(other.unchecked, unchecked) || other.unchecked == unchecked)&&(identical(other.freedBytes, freedBytes) || other.freedBytes == freedBytes));
}


@override
int get hashCode {
    return Object.hash(runtimeType,key,kind,const DeepCollectionEquality().hash(_members),verdict,const DeepCollectionEquality().hash(_keeperFindings),unchecked,freedBytes);
}

@override
String toString() {
    return 'DuplicateGroupInfo(key: $key, kind: $kind, members: $members, verdict: $verdict, keeperFindings: $keeperFindings, unchecked: $unchecked, freedBytes: $freedBytes)';
}


}

/// @nodoc
abstract mixin class _$DuplicateGroupInfoCopyWith<$Res> implements $DuplicateGroupInfoCopyWith<$Res> {
  factory _$DuplicateGroupInfoCopyWith(_DuplicateGroupInfo value, $Res Function(_DuplicateGroupInfo) _then) = __$DuplicateGroupInfoCopyWithImpl;
@override @useResult
$Res call({
 String key, String kind, List<DuplicateMemberInfo> members, DuplicateVerdictKind verdict, List<DuplicateFindingInfo> keeperFindings, bool unchecked, PlatformInt64 freedBytes
});




}
/// @nodoc
class __$DuplicateGroupInfoCopyWithImpl<$Res>
    implements _$DuplicateGroupInfoCopyWith<$Res> {
  __$DuplicateGroupInfoCopyWithImpl(this._self, this._then);

  final _DuplicateGroupInfo _self;
  final $Res Function(_DuplicateGroupInfo) _then;

/// Create a copy of DuplicateGroupInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? key = null,Object? kind = null,Object? members = null,Object? verdict = null,Object? keeperFindings = null,Object? unchecked = null,Object? freedBytes = null,}) {
  return _then(_DuplicateGroupInfo(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,members: null == members ? _self._members : members // ignore: cast_nullable_to_non_nullable
as List<DuplicateMemberInfo>,verdict: null == verdict ? _self.verdict : verdict // ignore: cast_nullable_to_non_nullable
as DuplicateVerdictKind,keeperFindings: null == keeperFindings ? _self._keeperFindings : keeperFindings // ignore: cast_nullable_to_non_nullable
as List<DuplicateFindingInfo>,unchecked: null == unchecked ? _self.unchecked : unchecked // ignore: cast_nullable_to_non_nullable
as bool,freedBytes: null == freedBytes ? _self.freedBytes : freedBytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$DuplicateKindTotals {

 PlatformInt64 get groups; PlatformInt64 get bytes;
/// Create a copy of DuplicateKindTotals
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicateKindTotalsCopyWith<DuplicateKindTotals> get copyWith => _$DuplicateKindTotalsCopyWithImpl<DuplicateKindTotals>(this as DuplicateKindTotals, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicateKindTotals;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicateKindTotals&&(identical(other.groups, _this.groups) || other.groups == _this.groups)&&(identical(other.bytes, _this.bytes) || other.bytes == _this.bytes));
}


@override
int get hashCode {
  final _this = this as DuplicateKindTotals;
  return Object.hash(runtimeType,_this.groups,_this.bytes);
}

@override
String toString() {
  final _this = this as DuplicateKindTotals;
  return 'DuplicateKindTotals(groups: ${_this.groups}, bytes: ${_this.bytes})';
}


}

/// @nodoc
abstract mixin class $DuplicateKindTotalsCopyWith<$Res>  {
  factory $DuplicateKindTotalsCopyWith(DuplicateKindTotals value, $Res Function(DuplicateKindTotals) _then) = _$DuplicateKindTotalsCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 groups, PlatformInt64 bytes
});




}
/// @nodoc
class _$DuplicateKindTotalsCopyWithImpl<$Res>
    implements $DuplicateKindTotalsCopyWith<$Res> {
  _$DuplicateKindTotalsCopyWithImpl(this._self, this._then);

  final DuplicateKindTotals _self;
  final $Res Function(DuplicateKindTotals) _then;

/// Create a copy of DuplicateKindTotals
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? groups = null,Object? bytes = null,}) {
  return _then(DuplicateKindTotals(
groups: null == groups ? _self.groups : groups // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [DuplicateKindTotals].
extension DuplicateKindTotalsPatterns on DuplicateKindTotals {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicateKindTotals value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicateKindTotals() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicateKindTotals value)  $default,){
final _that = this;
switch (_that) {
case _DuplicateKindTotals():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicateKindTotals value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicateKindTotals() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 groups,  PlatformInt64 bytes)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicateKindTotals() when $default != null:
return $default(_that.groups,_that.bytes);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 groups,  PlatformInt64 bytes)  $default,) {final _that = this;
switch (_that) {
case _DuplicateKindTotals():
return $default(_that.groups,_that.bytes);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 groups,  PlatformInt64 bytes)?  $default,) {final _that = this;
switch (_that) {
case _DuplicateKindTotals() when $default != null:
return $default(_that.groups,_that.bytes);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicateKindTotals implements DuplicateKindTotals {
  const _DuplicateKindTotals({required this.groups, required this.bytes});
  

@override final  PlatformInt64 groups;
@override final  PlatformInt64 bytes;

/// Create a copy of DuplicateKindTotals
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicateKindTotalsCopyWith<_DuplicateKindTotals> get copyWith => __$DuplicateKindTotalsCopyWithImpl<_DuplicateKindTotals>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicateKindTotals&&(identical(other.groups, groups) || other.groups == groups)&&(identical(other.bytes, bytes) || other.bytes == bytes));
}


@override
int get hashCode {
    return Object.hash(runtimeType,groups,bytes);
}

@override
String toString() {
    return 'DuplicateKindTotals(groups: $groups, bytes: $bytes)';
}


}

/// @nodoc
abstract mixin class _$DuplicateKindTotalsCopyWith<$Res> implements $DuplicateKindTotalsCopyWith<$Res> {
  factory _$DuplicateKindTotalsCopyWith(_DuplicateKindTotals value, $Res Function(_DuplicateKindTotals) _then) = __$DuplicateKindTotalsCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 groups, PlatformInt64 bytes
});




}
/// @nodoc
class __$DuplicateKindTotalsCopyWithImpl<$Res>
    implements _$DuplicateKindTotalsCopyWith<$Res> {
  __$DuplicateKindTotalsCopyWithImpl(this._self, this._then);

  final _DuplicateKindTotals _self;
  final $Res Function(_DuplicateKindTotals) _then;

/// Create a copy of DuplicateKindTotals
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? groups = null,Object? bytes = null,}) {
  return _then(_DuplicateKindTotals(
groups: null == groups ? _self.groups : groups // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$DuplicateMeasuredInfo {

 DuplicateGroupInfo? get group;
/// Create a copy of DuplicateMeasuredInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicateMeasuredInfoCopyWith<DuplicateMeasuredInfo> get copyWith => _$DuplicateMeasuredInfoCopyWithImpl<DuplicateMeasuredInfo>(this as DuplicateMeasuredInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicateMeasuredInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicateMeasuredInfo&&(identical(other.group, _this.group) || other.group == _this.group));
}


@override
int get hashCode {
  final _this = this as DuplicateMeasuredInfo;
  return Object.hash(runtimeType,_this.group);
}

@override
String toString() {
  final _this = this as DuplicateMeasuredInfo;
  return 'DuplicateMeasuredInfo(group: ${_this.group})';
}


}

/// @nodoc
abstract mixin class $DuplicateMeasuredInfoCopyWith<$Res>  {
  factory $DuplicateMeasuredInfoCopyWith(DuplicateMeasuredInfo value, $Res Function(DuplicateMeasuredInfo) _then) = _$DuplicateMeasuredInfoCopyWithImpl;
@useResult
$Res call({
 DuplicateGroupInfo? group
});


$DuplicateGroupInfoCopyWith<$Res>? get group;

}
/// @nodoc
class _$DuplicateMeasuredInfoCopyWithImpl<$Res>
    implements $DuplicateMeasuredInfoCopyWith<$Res> {
  _$DuplicateMeasuredInfoCopyWithImpl(this._self, this._then);

  final DuplicateMeasuredInfo _self;
  final $Res Function(DuplicateMeasuredInfo) _then;

/// Create a copy of DuplicateMeasuredInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? group = freezed,}) {
  return _then(DuplicateMeasuredInfo(
group: freezed == group ? _self.group : group // ignore: cast_nullable_to_non_nullable
as DuplicateGroupInfo?,
  ));
}
/// Create a copy of DuplicateMeasuredInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$DuplicateGroupInfoCopyWith<$Res>? get group {
    if (_self.group == null) {
    return null;
  }

  return $DuplicateGroupInfoCopyWith<$Res>(_self.group!, (value) {
    return _then(_self.copyWith(group: value));
  });
}
}


/// Adds pattern-matching-related methods to [DuplicateMeasuredInfo].
extension DuplicateMeasuredInfoPatterns on DuplicateMeasuredInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicateMeasuredInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicateMeasuredInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicateMeasuredInfo value)  $default,){
final _that = this;
switch (_that) {
case _DuplicateMeasuredInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicateMeasuredInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicateMeasuredInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( DuplicateGroupInfo? group)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicateMeasuredInfo() when $default != null:
return $default(_that.group);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( DuplicateGroupInfo? group)  $default,) {final _that = this;
switch (_that) {
case _DuplicateMeasuredInfo():
return $default(_that.group);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( DuplicateGroupInfo? group)?  $default,) {final _that = this;
switch (_that) {
case _DuplicateMeasuredInfo() when $default != null:
return $default(_that.group);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicateMeasuredInfo implements DuplicateMeasuredInfo {
  const _DuplicateMeasuredInfo({this.group});
  

@override final  DuplicateGroupInfo? group;

/// Create a copy of DuplicateMeasuredInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicateMeasuredInfoCopyWith<_DuplicateMeasuredInfo> get copyWith => __$DuplicateMeasuredInfoCopyWithImpl<_DuplicateMeasuredInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicateMeasuredInfo&&(identical(other.group, group) || other.group == group));
}


@override
int get hashCode {
    return Object.hash(runtimeType,group);
}

@override
String toString() {
    return 'DuplicateMeasuredInfo(group: $group)';
}


}

/// @nodoc
abstract mixin class _$DuplicateMeasuredInfoCopyWith<$Res> implements $DuplicateMeasuredInfoCopyWith<$Res> {
  factory _$DuplicateMeasuredInfoCopyWith(_DuplicateMeasuredInfo value, $Res Function(_DuplicateMeasuredInfo) _then) = __$DuplicateMeasuredInfoCopyWithImpl;
@override @useResult
$Res call({
 DuplicateGroupInfo? group
});


@override $DuplicateGroupInfoCopyWith<$Res>? get group;

}
/// @nodoc
class __$DuplicateMeasuredInfoCopyWithImpl<$Res>
    implements _$DuplicateMeasuredInfoCopyWith<$Res> {
  __$DuplicateMeasuredInfoCopyWithImpl(this._self, this._then);

  final _DuplicateMeasuredInfo _self;
  final $Res Function(_DuplicateMeasuredInfo) _then;

/// Create a copy of DuplicateMeasuredInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? group = freezed,}) {
  return _then(_DuplicateMeasuredInfo(
group: freezed == group ? _self.group : group // ignore: cast_nullable_to_non_nullable
as DuplicateGroupInfo?,
  ));
}

/// Create a copy of DuplicateMeasuredInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$DuplicateGroupInfoCopyWith<$Res>? get group {
    if (_self.group == null) {
    return null;
  }

  return $DuplicateGroupInfoCopyWith<$Res>(_self.group!, (value) {
    return _then(_self.copyWith(group: value));
  });
}
}

/// @nodoc
mixin _$DuplicateMemberInfo {

 PhotoInfo get photo; int? get width; int? get height; DuplicatePhotoFormat? get format; List<DuplicateFindingInfo> get findings; List<DuplicateMark> get marks;
/// Create a copy of DuplicateMemberInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicateMemberInfoCopyWith<DuplicateMemberInfo> get copyWith => _$DuplicateMemberInfoCopyWithImpl<DuplicateMemberInfo>(this as DuplicateMemberInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicateMemberInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicateMemberInfo&&(identical(other.photo, _this.photo) || other.photo == _this.photo)&&(identical(other.width, _this.width) || other.width == _this.width)&&(identical(other.height, _this.height) || other.height == _this.height)&&(identical(other.format, _this.format) || other.format == _this.format)&&const DeepCollectionEquality().equals(other.findings, _this.findings)&&const DeepCollectionEquality().equals(other.marks, _this.marks));
}


@override
int get hashCode {
  final _this = this as DuplicateMemberInfo;
  return Object.hash(runtimeType,_this.photo,_this.width,_this.height,_this.format,const DeepCollectionEquality().hash(_this.findings),const DeepCollectionEquality().hash(_this.marks));
}

@override
String toString() {
  final _this = this as DuplicateMemberInfo;
  return 'DuplicateMemberInfo(photo: ${_this.photo}, width: ${_this.width}, height: ${_this.height}, format: ${_this.format}, findings: ${_this.findings}, marks: ${_this.marks})';
}


}

/// @nodoc
abstract mixin class $DuplicateMemberInfoCopyWith<$Res>  {
  factory $DuplicateMemberInfoCopyWith(DuplicateMemberInfo value, $Res Function(DuplicateMemberInfo) _then) = _$DuplicateMemberInfoCopyWithImpl;
@useResult
$Res call({
 PhotoInfo photo, int? width, int? height, DuplicatePhotoFormat? format, List<DuplicateFindingInfo> findings, List<DuplicateMark> marks
});


$PhotoInfoCopyWith<$Res> get photo;

}
/// @nodoc
class _$DuplicateMemberInfoCopyWithImpl<$Res>
    implements $DuplicateMemberInfoCopyWith<$Res> {
  _$DuplicateMemberInfoCopyWithImpl(this._self, this._then);

  final DuplicateMemberInfo _self;
  final $Res Function(DuplicateMemberInfo) _then;

/// Create a copy of DuplicateMemberInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? photo = null,Object? width = freezed,Object? height = freezed,Object? format = freezed,Object? findings = null,Object? marks = null,}) {
  return _then(DuplicateMemberInfo(
photo: null == photo ? _self.photo : photo // ignore: cast_nullable_to_non_nullable
as PhotoInfo,width: freezed == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as int?,height: freezed == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as int?,format: freezed == format ? _self.format : format // ignore: cast_nullable_to_non_nullable
as DuplicatePhotoFormat?,findings: null == findings ? _self.findings : findings // ignore: cast_nullable_to_non_nullable
as List<DuplicateFindingInfo>,marks: null == marks ? _self.marks : marks // ignore: cast_nullable_to_non_nullable
as List<DuplicateMark>,
  ));
}
/// Create a copy of DuplicateMemberInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$PhotoInfoCopyWith<$Res> get photo {
  
  return $PhotoInfoCopyWith<$Res>(_self.photo, (value) {
    return _then(_self.copyWith(photo: value));
  });
}
}


/// Adds pattern-matching-related methods to [DuplicateMemberInfo].
extension DuplicateMemberInfoPatterns on DuplicateMemberInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicateMemberInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicateMemberInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicateMemberInfo value)  $default,){
final _that = this;
switch (_that) {
case _DuplicateMemberInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicateMemberInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicateMemberInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PhotoInfo photo,  int? width,  int? height,  DuplicatePhotoFormat? format,  List<DuplicateFindingInfo> findings,  List<DuplicateMark> marks)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicateMemberInfo() when $default != null:
return $default(_that.photo,_that.width,_that.height,_that.format,_that.findings,_that.marks);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PhotoInfo photo,  int? width,  int? height,  DuplicatePhotoFormat? format,  List<DuplicateFindingInfo> findings,  List<DuplicateMark> marks)  $default,) {final _that = this;
switch (_that) {
case _DuplicateMemberInfo():
return $default(_that.photo,_that.width,_that.height,_that.format,_that.findings,_that.marks);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PhotoInfo photo,  int? width,  int? height,  DuplicatePhotoFormat? format,  List<DuplicateFindingInfo> findings,  List<DuplicateMark> marks)?  $default,) {final _that = this;
switch (_that) {
case _DuplicateMemberInfo() when $default != null:
return $default(_that.photo,_that.width,_that.height,_that.format,_that.findings,_that.marks);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicateMemberInfo implements DuplicateMemberInfo {
  const _DuplicateMemberInfo({required this.photo, this.width, this.height, this.format, required  List<DuplicateFindingInfo> findings, required  List<DuplicateMark> marks}): _findings = findings,_marks = marks;
  

@override final  PhotoInfo photo;
@override final  int? width;
@override final  int? height;
@override final  DuplicatePhotoFormat? format;
 final  List<DuplicateFindingInfo> _findings;
@override List<DuplicateFindingInfo> get findings {
  if (_findings is EqualUnmodifiableListView) return _findings;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_findings);
}

 final  List<DuplicateMark> _marks;
@override List<DuplicateMark> get marks {
  if (_marks is EqualUnmodifiableListView) return _marks;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_marks);
}


/// Create a copy of DuplicateMemberInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicateMemberInfoCopyWith<_DuplicateMemberInfo> get copyWith => __$DuplicateMemberInfoCopyWithImpl<_DuplicateMemberInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicateMemberInfo&&(identical(other.photo, photo) || other.photo == photo)&&(identical(other.width, width) || other.width == width)&&(identical(other.height, height) || other.height == height)&&(identical(other.format, format) || other.format == format)&&const DeepCollectionEquality().equals(other.findings, _findings)&&const DeepCollectionEquality().equals(other.marks, _marks));
}


@override
int get hashCode {
    return Object.hash(runtimeType,photo,width,height,format,const DeepCollectionEquality().hash(_findings),const DeepCollectionEquality().hash(_marks));
}

@override
String toString() {
    return 'DuplicateMemberInfo(photo: $photo, width: $width, height: $height, format: $format, findings: $findings, marks: $marks)';
}


}

/// @nodoc
abstract mixin class _$DuplicateMemberInfoCopyWith<$Res> implements $DuplicateMemberInfoCopyWith<$Res> {
  factory _$DuplicateMemberInfoCopyWith(_DuplicateMemberInfo value, $Res Function(_DuplicateMemberInfo) _then) = __$DuplicateMemberInfoCopyWithImpl;
@override @useResult
$Res call({
 PhotoInfo photo, int? width, int? height, DuplicatePhotoFormat? format, List<DuplicateFindingInfo> findings, List<DuplicateMark> marks
});


@override $PhotoInfoCopyWith<$Res> get photo;

}
/// @nodoc
class __$DuplicateMemberInfoCopyWithImpl<$Res>
    implements _$DuplicateMemberInfoCopyWith<$Res> {
  __$DuplicateMemberInfoCopyWithImpl(this._self, this._then);

  final _DuplicateMemberInfo _self;
  final $Res Function(_DuplicateMemberInfo) _then;

/// Create a copy of DuplicateMemberInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? photo = null,Object? width = freezed,Object? height = freezed,Object? format = freezed,Object? findings = null,Object? marks = null,}) {
  return _then(_DuplicateMemberInfo(
photo: null == photo ? _self.photo : photo // ignore: cast_nullable_to_non_nullable
as PhotoInfo,width: freezed == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as int?,height: freezed == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as int?,format: freezed == format ? _self.format : format // ignore: cast_nullable_to_non_nullable
as DuplicatePhotoFormat?,findings: null == findings ? _self._findings : findings // ignore: cast_nullable_to_non_nullable
as List<DuplicateFindingInfo>,marks: null == marks ? _self._marks : marks // ignore: cast_nullable_to_non_nullable
as List<DuplicateMark>,
  ));
}

/// Create a copy of DuplicateMemberInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$PhotoInfoCopyWith<$Res> get photo {
  
  return $PhotoInfoCopyWith<$Res>(_self.photo, (value) {
    return _then(_self.copyWith(photo: value));
  });
}
}

/// @nodoc
mixin _$DuplicateMergeChoice {

 String get key; String get keeper;
/// Create a copy of DuplicateMergeChoice
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicateMergeChoiceCopyWith<DuplicateMergeChoice> get copyWith => _$DuplicateMergeChoiceCopyWithImpl<DuplicateMergeChoice>(this as DuplicateMergeChoice, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicateMergeChoice;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicateMergeChoice&&(identical(other.key, _this.key) || other.key == _this.key)&&(identical(other.keeper, _this.keeper) || other.keeper == _this.keeper));
}


@override
int get hashCode {
  final _this = this as DuplicateMergeChoice;
  return Object.hash(runtimeType,_this.key,_this.keeper);
}

@override
String toString() {
  final _this = this as DuplicateMergeChoice;
  return 'DuplicateMergeChoice(key: ${_this.key}, keeper: ${_this.keeper})';
}


}

/// @nodoc
abstract mixin class $DuplicateMergeChoiceCopyWith<$Res>  {
  factory $DuplicateMergeChoiceCopyWith(DuplicateMergeChoice value, $Res Function(DuplicateMergeChoice) _then) = _$DuplicateMergeChoiceCopyWithImpl;
@useResult
$Res call({
 String key, String keeper
});




}
/// @nodoc
class _$DuplicateMergeChoiceCopyWithImpl<$Res>
    implements $DuplicateMergeChoiceCopyWith<$Res> {
  _$DuplicateMergeChoiceCopyWithImpl(this._self, this._then);

  final DuplicateMergeChoice _self;
  final $Res Function(DuplicateMergeChoice) _then;

/// Create a copy of DuplicateMergeChoice
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? key = null,Object? keeper = null,}) {
  return _then(DuplicateMergeChoice(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,keeper: null == keeper ? _self.keeper : keeper // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [DuplicateMergeChoice].
extension DuplicateMergeChoicePatterns on DuplicateMergeChoice {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicateMergeChoice value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicateMergeChoice() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicateMergeChoice value)  $default,){
final _that = this;
switch (_that) {
case _DuplicateMergeChoice():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicateMergeChoice value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicateMergeChoice() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String key,  String keeper)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicateMergeChoice() when $default != null:
return $default(_that.key,_that.keeper);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String key,  String keeper)  $default,) {final _that = this;
switch (_that) {
case _DuplicateMergeChoice():
return $default(_that.key,_that.keeper);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String key,  String keeper)?  $default,) {final _that = this;
switch (_that) {
case _DuplicateMergeChoice() when $default != null:
return $default(_that.key,_that.keeper);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicateMergeChoice implements DuplicateMergeChoice {
  const _DuplicateMergeChoice({required this.key, required this.keeper});
  

@override final  String key;
@override final  String keeper;

/// Create a copy of DuplicateMergeChoice
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicateMergeChoiceCopyWith<_DuplicateMergeChoice> get copyWith => __$DuplicateMergeChoiceCopyWithImpl<_DuplicateMergeChoice>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicateMergeChoice&&(identical(other.key, key) || other.key == key)&&(identical(other.keeper, keeper) || other.keeper == keeper));
}


@override
int get hashCode {
    return Object.hash(runtimeType,key,keeper);
}

@override
String toString() {
    return 'DuplicateMergeChoice(key: $key, keeper: $keeper)';
}


}

/// @nodoc
abstract mixin class _$DuplicateMergeChoiceCopyWith<$Res> implements $DuplicateMergeChoiceCopyWith<$Res> {
  factory _$DuplicateMergeChoiceCopyWith(_DuplicateMergeChoice value, $Res Function(_DuplicateMergeChoice) _then) = __$DuplicateMergeChoiceCopyWithImpl;
@override @useResult
$Res call({
 String key, String keeper
});




}
/// @nodoc
class __$DuplicateMergeChoiceCopyWithImpl<$Res>
    implements _$DuplicateMergeChoiceCopyWith<$Res> {
  __$DuplicateMergeChoiceCopyWithImpl(this._self, this._then);

  final _DuplicateMergeChoice _self;
  final $Res Function(_DuplicateMergeChoice) _then;

/// Create a copy of DuplicateMergeChoice
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? key = null,Object? keeper = null,}) {
  return _then(_DuplicateMergeChoice(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,keeper: null == keeper ? _self.keeper : keeper // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$DuplicateMergeFailure {

 String get key; String get message;
/// Create a copy of DuplicateMergeFailure
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicateMergeFailureCopyWith<DuplicateMergeFailure> get copyWith => _$DuplicateMergeFailureCopyWithImpl<DuplicateMergeFailure>(this as DuplicateMergeFailure, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicateMergeFailure;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicateMergeFailure&&(identical(other.key, _this.key) || other.key == _this.key)&&(identical(other.message, _this.message) || other.message == _this.message));
}


@override
int get hashCode {
  final _this = this as DuplicateMergeFailure;
  return Object.hash(runtimeType,_this.key,_this.message);
}

@override
String toString() {
  final _this = this as DuplicateMergeFailure;
  return 'DuplicateMergeFailure(key: ${_this.key}, message: ${_this.message})';
}


}

/// @nodoc
abstract mixin class $DuplicateMergeFailureCopyWith<$Res>  {
  factory $DuplicateMergeFailureCopyWith(DuplicateMergeFailure value, $Res Function(DuplicateMergeFailure) _then) = _$DuplicateMergeFailureCopyWithImpl;
@useResult
$Res call({
 String key, String message
});




}
/// @nodoc
class _$DuplicateMergeFailureCopyWithImpl<$Res>
    implements $DuplicateMergeFailureCopyWith<$Res> {
  _$DuplicateMergeFailureCopyWithImpl(this._self, this._then);

  final DuplicateMergeFailure _self;
  final $Res Function(DuplicateMergeFailure) _then;

/// Create a copy of DuplicateMergeFailure
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? key = null,Object? message = null,}) {
  return _then(DuplicateMergeFailure(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [DuplicateMergeFailure].
extension DuplicateMergeFailurePatterns on DuplicateMergeFailure {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicateMergeFailure value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicateMergeFailure() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicateMergeFailure value)  $default,){
final _that = this;
switch (_that) {
case _DuplicateMergeFailure():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicateMergeFailure value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicateMergeFailure() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String key,  String message)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicateMergeFailure() when $default != null:
return $default(_that.key,_that.message);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String key,  String message)  $default,) {final _that = this;
switch (_that) {
case _DuplicateMergeFailure():
return $default(_that.key,_that.message);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String key,  String message)?  $default,) {final _that = this;
switch (_that) {
case _DuplicateMergeFailure() when $default != null:
return $default(_that.key,_that.message);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicateMergeFailure implements DuplicateMergeFailure {
  const _DuplicateMergeFailure({required this.key, required this.message});
  

@override final  String key;
@override final  String message;

/// Create a copy of DuplicateMergeFailure
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicateMergeFailureCopyWith<_DuplicateMergeFailure> get copyWith => __$DuplicateMergeFailureCopyWithImpl<_DuplicateMergeFailure>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicateMergeFailure&&(identical(other.key, key) || other.key == key)&&(identical(other.message, message) || other.message == message));
}


@override
int get hashCode {
    return Object.hash(runtimeType,key,message);
}

@override
String toString() {
    return 'DuplicateMergeFailure(key: $key, message: $message)';
}


}

/// @nodoc
abstract mixin class _$DuplicateMergeFailureCopyWith<$Res> implements $DuplicateMergeFailureCopyWith<$Res> {
  factory _$DuplicateMergeFailureCopyWith(_DuplicateMergeFailure value, $Res Function(_DuplicateMergeFailure) _then) = __$DuplicateMergeFailureCopyWithImpl;
@override @useResult
$Res call({
 String key, String message
});




}
/// @nodoc
class __$DuplicateMergeFailureCopyWithImpl<$Res>
    implements _$DuplicateMergeFailureCopyWith<$Res> {
  __$DuplicateMergeFailureCopyWithImpl(this._self, this._then);

  final _DuplicateMergeFailure _self;
  final $Res Function(_DuplicateMergeFailure) _then;

/// Create a copy of DuplicateMergeFailure
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? key = null,Object? message = null,}) {
  return _then(_DuplicateMergeFailure(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$DuplicateMergeOutcome {

 List<String> get merged; List<DuplicateMergeFailure> get failed; String? get undo;
/// Create a copy of DuplicateMergeOutcome
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicateMergeOutcomeCopyWith<DuplicateMergeOutcome> get copyWith => _$DuplicateMergeOutcomeCopyWithImpl<DuplicateMergeOutcome>(this as DuplicateMergeOutcome, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicateMergeOutcome;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicateMergeOutcome&&const DeepCollectionEquality().equals(other.merged, _this.merged)&&const DeepCollectionEquality().equals(other.failed, _this.failed)&&(identical(other.undo, _this.undo) || other.undo == _this.undo));
}


@override
int get hashCode {
  final _this = this as DuplicateMergeOutcome;
  return Object.hash(runtimeType,const DeepCollectionEquality().hash(_this.merged),const DeepCollectionEquality().hash(_this.failed),_this.undo);
}

@override
String toString() {
  final _this = this as DuplicateMergeOutcome;
  return 'DuplicateMergeOutcome(merged: ${_this.merged}, failed: ${_this.failed}, undo: ${_this.undo})';
}


}

/// @nodoc
abstract mixin class $DuplicateMergeOutcomeCopyWith<$Res>  {
  factory $DuplicateMergeOutcomeCopyWith(DuplicateMergeOutcome value, $Res Function(DuplicateMergeOutcome) _then) = _$DuplicateMergeOutcomeCopyWithImpl;
@useResult
$Res call({
 List<String> merged, List<DuplicateMergeFailure> failed, String? undo
});




}
/// @nodoc
class _$DuplicateMergeOutcomeCopyWithImpl<$Res>
    implements $DuplicateMergeOutcomeCopyWith<$Res> {
  _$DuplicateMergeOutcomeCopyWithImpl(this._self, this._then);

  final DuplicateMergeOutcome _self;
  final $Res Function(DuplicateMergeOutcome) _then;

/// Create a copy of DuplicateMergeOutcome
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? merged = null,Object? failed = null,Object? undo = freezed,}) {
  return _then(DuplicateMergeOutcome(
merged: null == merged ? _self.merged : merged // ignore: cast_nullable_to_non_nullable
as List<String>,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as List<DuplicateMergeFailure>,undo: freezed == undo ? _self.undo : undo // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [DuplicateMergeOutcome].
extension DuplicateMergeOutcomePatterns on DuplicateMergeOutcome {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicateMergeOutcome value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicateMergeOutcome() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicateMergeOutcome value)  $default,){
final _that = this;
switch (_that) {
case _DuplicateMergeOutcome():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicateMergeOutcome value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicateMergeOutcome() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( List<String> merged,  List<DuplicateMergeFailure> failed,  String? undo)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicateMergeOutcome() when $default != null:
return $default(_that.merged,_that.failed,_that.undo);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( List<String> merged,  List<DuplicateMergeFailure> failed,  String? undo)  $default,) {final _that = this;
switch (_that) {
case _DuplicateMergeOutcome():
return $default(_that.merged,_that.failed,_that.undo);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( List<String> merged,  List<DuplicateMergeFailure> failed,  String? undo)?  $default,) {final _that = this;
switch (_that) {
case _DuplicateMergeOutcome() when $default != null:
return $default(_that.merged,_that.failed,_that.undo);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicateMergeOutcome implements DuplicateMergeOutcome {
  const _DuplicateMergeOutcome({required  List<String> merged, required  List<DuplicateMergeFailure> failed, this.undo}): _merged = merged,_failed = failed;
  

 final  List<String> _merged;
@override List<String> get merged {
  if (_merged is EqualUnmodifiableListView) return _merged;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_merged);
}

 final  List<DuplicateMergeFailure> _failed;
@override List<DuplicateMergeFailure> get failed {
  if (_failed is EqualUnmodifiableListView) return _failed;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_failed);
}

@override final  String? undo;

/// Create a copy of DuplicateMergeOutcome
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicateMergeOutcomeCopyWith<_DuplicateMergeOutcome> get copyWith => __$DuplicateMergeOutcomeCopyWithImpl<_DuplicateMergeOutcome>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicateMergeOutcome&&const DeepCollectionEquality().equals(other.merged, _merged)&&const DeepCollectionEquality().equals(other.failed, _failed)&&(identical(other.undo, undo) || other.undo == undo));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_merged),const DeepCollectionEquality().hash(_failed),undo);
}

@override
String toString() {
    return 'DuplicateMergeOutcome(merged: $merged, failed: $failed, undo: $undo)';
}


}

/// @nodoc
abstract mixin class _$DuplicateMergeOutcomeCopyWith<$Res> implements $DuplicateMergeOutcomeCopyWith<$Res> {
  factory _$DuplicateMergeOutcomeCopyWith(_DuplicateMergeOutcome value, $Res Function(_DuplicateMergeOutcome) _then) = __$DuplicateMergeOutcomeCopyWithImpl;
@override @useResult
$Res call({
 List<String> merged, List<DuplicateMergeFailure> failed, String? undo
});




}
/// @nodoc
class __$DuplicateMergeOutcomeCopyWithImpl<$Res>
    implements _$DuplicateMergeOutcomeCopyWith<$Res> {
  __$DuplicateMergeOutcomeCopyWithImpl(this._self, this._then);

  final _DuplicateMergeOutcome _self;
  final $Res Function(_DuplicateMergeOutcome) _then;

/// Create a copy of DuplicateMergeOutcome
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? merged = null,Object? failed = null,Object? undo = freezed,}) {
  return _then(_DuplicateMergeOutcome(
merged: null == merged ? _self._merged : merged // ignore: cast_nullable_to_non_nullable
as List<String>,failed: null == failed ? _self._failed : failed // ignore: cast_nullable_to_non_nullable
as List<DuplicateMergeFailure>,undo: freezed == undo ? _self.undo : undo // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$DuplicateMergePreview {

 List<String> get albums; bool get favorite; bool get liveClip; PlatformInt64 get people; List<DuplicateMergeField> get fields; PlatformInt64 get deleted;
/// Create a copy of DuplicateMergePreview
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicateMergePreviewCopyWith<DuplicateMergePreview> get copyWith => _$DuplicateMergePreviewCopyWithImpl<DuplicateMergePreview>(this as DuplicateMergePreview, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicateMergePreview;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicateMergePreview&&const DeepCollectionEquality().equals(other.albums, _this.albums)&&(identical(other.favorite, _this.favorite) || other.favorite == _this.favorite)&&(identical(other.liveClip, _this.liveClip) || other.liveClip == _this.liveClip)&&(identical(other.people, _this.people) || other.people == _this.people)&&const DeepCollectionEquality().equals(other.fields, _this.fields)&&(identical(other.deleted, _this.deleted) || other.deleted == _this.deleted));
}


@override
int get hashCode {
  final _this = this as DuplicateMergePreview;
  return Object.hash(runtimeType,const DeepCollectionEquality().hash(_this.albums),_this.favorite,_this.liveClip,_this.people,const DeepCollectionEquality().hash(_this.fields),_this.deleted);
}

@override
String toString() {
  final _this = this as DuplicateMergePreview;
  return 'DuplicateMergePreview(albums: ${_this.albums}, favorite: ${_this.favorite}, liveClip: ${_this.liveClip}, people: ${_this.people}, fields: ${_this.fields}, deleted: ${_this.deleted})';
}


}

/// @nodoc
abstract mixin class $DuplicateMergePreviewCopyWith<$Res>  {
  factory $DuplicateMergePreviewCopyWith(DuplicateMergePreview value, $Res Function(DuplicateMergePreview) _then) = _$DuplicateMergePreviewCopyWithImpl;
@useResult
$Res call({
 List<String> albums, bool favorite, bool liveClip, PlatformInt64 people, List<DuplicateMergeField> fields, PlatformInt64 deleted
});




}
/// @nodoc
class _$DuplicateMergePreviewCopyWithImpl<$Res>
    implements $DuplicateMergePreviewCopyWith<$Res> {
  _$DuplicateMergePreviewCopyWithImpl(this._self, this._then);

  final DuplicateMergePreview _self;
  final $Res Function(DuplicateMergePreview) _then;

/// Create a copy of DuplicateMergePreview
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? albums = null,Object? favorite = null,Object? liveClip = null,Object? people = null,Object? fields = null,Object? deleted = null,}) {
  return _then(DuplicateMergePreview(
albums: null == albums ? _self.albums : albums // ignore: cast_nullable_to_non_nullable
as List<String>,favorite: null == favorite ? _self.favorite : favorite // ignore: cast_nullable_to_non_nullable
as bool,liveClip: null == liveClip ? _self.liveClip : liveClip // ignore: cast_nullable_to_non_nullable
as bool,people: null == people ? _self.people : people // ignore: cast_nullable_to_non_nullable
as PlatformInt64,fields: null == fields ? _self.fields : fields // ignore: cast_nullable_to_non_nullable
as List<DuplicateMergeField>,deleted: null == deleted ? _self.deleted : deleted // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [DuplicateMergePreview].
extension DuplicateMergePreviewPatterns on DuplicateMergePreview {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicateMergePreview value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicateMergePreview() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicateMergePreview value)  $default,){
final _that = this;
switch (_that) {
case _DuplicateMergePreview():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicateMergePreview value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicateMergePreview() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( List<String> albums,  bool favorite,  bool liveClip,  PlatformInt64 people,  List<DuplicateMergeField> fields,  PlatformInt64 deleted)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicateMergePreview() when $default != null:
return $default(_that.albums,_that.favorite,_that.liveClip,_that.people,_that.fields,_that.deleted);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( List<String> albums,  bool favorite,  bool liveClip,  PlatformInt64 people,  List<DuplicateMergeField> fields,  PlatformInt64 deleted)  $default,) {final _that = this;
switch (_that) {
case _DuplicateMergePreview():
return $default(_that.albums,_that.favorite,_that.liveClip,_that.people,_that.fields,_that.deleted);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( List<String> albums,  bool favorite,  bool liveClip,  PlatformInt64 people,  List<DuplicateMergeField> fields,  PlatformInt64 deleted)?  $default,) {final _that = this;
switch (_that) {
case _DuplicateMergePreview() when $default != null:
return $default(_that.albums,_that.favorite,_that.liveClip,_that.people,_that.fields,_that.deleted);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicateMergePreview implements DuplicateMergePreview {
  const _DuplicateMergePreview({required  List<String> albums, required this.favorite, required this.liveClip, required this.people, required  List<DuplicateMergeField> fields, required this.deleted}): _albums = albums,_fields = fields;
  

 final  List<String> _albums;
@override List<String> get albums {
  if (_albums is EqualUnmodifiableListView) return _albums;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_albums);
}

@override final  bool favorite;
@override final  bool liveClip;
@override final  PlatformInt64 people;
 final  List<DuplicateMergeField> _fields;
@override List<DuplicateMergeField> get fields {
  if (_fields is EqualUnmodifiableListView) return _fields;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_fields);
}

@override final  PlatformInt64 deleted;

/// Create a copy of DuplicateMergePreview
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicateMergePreviewCopyWith<_DuplicateMergePreview> get copyWith => __$DuplicateMergePreviewCopyWithImpl<_DuplicateMergePreview>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicateMergePreview&&const DeepCollectionEquality().equals(other.albums, _albums)&&(identical(other.favorite, favorite) || other.favorite == favorite)&&(identical(other.liveClip, liveClip) || other.liveClip == liveClip)&&(identical(other.people, people) || other.people == people)&&const DeepCollectionEquality().equals(other.fields, _fields)&&(identical(other.deleted, deleted) || other.deleted == deleted));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_albums),favorite,liveClip,people,const DeepCollectionEquality().hash(_fields),deleted);
}

@override
String toString() {
    return 'DuplicateMergePreview(albums: $albums, favorite: $favorite, liveClip: $liveClip, people: $people, fields: $fields, deleted: $deleted)';
}


}

/// @nodoc
abstract mixin class _$DuplicateMergePreviewCopyWith<$Res> implements $DuplicateMergePreviewCopyWith<$Res> {
  factory _$DuplicateMergePreviewCopyWith(_DuplicateMergePreview value, $Res Function(_DuplicateMergePreview) _then) = __$DuplicateMergePreviewCopyWithImpl;
@override @useResult
$Res call({
 List<String> albums, bool favorite, bool liveClip, PlatformInt64 people, List<DuplicateMergeField> fields, PlatformInt64 deleted
});




}
/// @nodoc
class __$DuplicateMergePreviewCopyWithImpl<$Res>
    implements _$DuplicateMergePreviewCopyWith<$Res> {
  __$DuplicateMergePreviewCopyWithImpl(this._self, this._then);

  final _DuplicateMergePreview _self;
  final $Res Function(_DuplicateMergePreview) _then;

/// Create a copy of DuplicateMergePreview
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? albums = null,Object? favorite = null,Object? liveClip = null,Object? people = null,Object? fields = null,Object? deleted = null,}) {
  return _then(_DuplicateMergePreview(
albums: null == albums ? _self._albums : albums // ignore: cast_nullable_to_non_nullable
as List<String>,favorite: null == favorite ? _self.favorite : favorite // ignore: cast_nullable_to_non_nullable
as bool,liveClip: null == liveClip ? _self.liveClip : liveClip // ignore: cast_nullable_to_non_nullable
as bool,people: null == people ? _self.people : people // ignore: cast_nullable_to_non_nullable
as PlatformInt64,fields: null == fields ? _self._fields : fields // ignore: cast_nullable_to_non_nullable
as List<DuplicateMergeField>,deleted: null == deleted ? _self.deleted : deleted // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$DuplicatePicture {

 String get key; Uint8List get rgba; int get width; int get height;
/// Create a copy of DuplicatePicture
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicatePictureCopyWith<DuplicatePicture> get copyWith => _$DuplicatePictureCopyWithImpl<DuplicatePicture>(this as DuplicatePicture, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicatePicture;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicatePicture&&(identical(other.key, _this.key) || other.key == _this.key)&&const DeepCollectionEquality().equals(other.rgba, _this.rgba)&&(identical(other.width, _this.width) || other.width == _this.width)&&(identical(other.height, _this.height) || other.height == _this.height));
}


@override
int get hashCode {
  final _this = this as DuplicatePicture;
  return Object.hash(runtimeType,_this.key,const DeepCollectionEquality().hash(_this.rgba),_this.width,_this.height);
}

@override
String toString() {
  final _this = this as DuplicatePicture;
  return 'DuplicatePicture(key: ${_this.key}, rgba: ${_this.rgba}, width: ${_this.width}, height: ${_this.height})';
}


}

/// @nodoc
abstract mixin class $DuplicatePictureCopyWith<$Res>  {
  factory $DuplicatePictureCopyWith(DuplicatePicture value, $Res Function(DuplicatePicture) _then) = _$DuplicatePictureCopyWithImpl;
@useResult
$Res call({
 String key, Uint8List rgba, int width, int height
});




}
/// @nodoc
class _$DuplicatePictureCopyWithImpl<$Res>
    implements $DuplicatePictureCopyWith<$Res> {
  _$DuplicatePictureCopyWithImpl(this._self, this._then);

  final DuplicatePicture _self;
  final $Res Function(DuplicatePicture) _then;

/// Create a copy of DuplicatePicture
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? key = null,Object? rgba = null,Object? width = null,Object? height = null,}) {
  return _then(DuplicatePicture(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,rgba: null == rgba ? _self.rgba : rgba // ignore: cast_nullable_to_non_nullable
as Uint8List,width: null == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as int,height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as int,
  ));
}

}


/// Adds pattern-matching-related methods to [DuplicatePicture].
extension DuplicatePicturePatterns on DuplicatePicture {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicatePicture value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicatePicture() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicatePicture value)  $default,){
final _that = this;
switch (_that) {
case _DuplicatePicture():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicatePicture value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicatePicture() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String key,  Uint8List rgba,  int width,  int height)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicatePicture() when $default != null:
return $default(_that.key,_that.rgba,_that.width,_that.height);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String key,  Uint8List rgba,  int width,  int height)  $default,) {final _that = this;
switch (_that) {
case _DuplicatePicture():
return $default(_that.key,_that.rgba,_that.width,_that.height);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String key,  Uint8List rgba,  int width,  int height)?  $default,) {final _that = this;
switch (_that) {
case _DuplicatePicture() when $default != null:
return $default(_that.key,_that.rgba,_that.width,_that.height);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicatePicture implements DuplicatePicture {
  const _DuplicatePicture({required this.key, required this.rgba, required this.width, required this.height});
  

@override final  String key;
@override final  Uint8List rgba;
@override final  int width;
@override final  int height;

/// Create a copy of DuplicatePicture
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicatePictureCopyWith<_DuplicatePicture> get copyWith => __$DuplicatePictureCopyWithImpl<_DuplicatePicture>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicatePicture&&(identical(other.key, key) || other.key == key)&&const DeepCollectionEquality().equals(other.rgba, rgba)&&(identical(other.width, width) || other.width == width)&&(identical(other.height, height) || other.height == height));
}


@override
int get hashCode {
    return Object.hash(runtimeType,key,const DeepCollectionEquality().hash(rgba),width,height);
}

@override
String toString() {
    return 'DuplicatePicture(key: $key, rgba: $rgba, width: $width, height: $height)';
}


}

/// @nodoc
abstract mixin class _$DuplicatePictureCopyWith<$Res> implements $DuplicatePictureCopyWith<$Res> {
  factory _$DuplicatePictureCopyWith(_DuplicatePicture value, $Res Function(_DuplicatePicture) _then) = __$DuplicatePictureCopyWithImpl;
@override @useResult
$Res call({
 String key, Uint8List rgba, int width, int height
});




}
/// @nodoc
class __$DuplicatePictureCopyWithImpl<$Res>
    implements _$DuplicatePictureCopyWith<$Res> {
  __$DuplicatePictureCopyWithImpl(this._self, this._then);

  final _DuplicatePicture _self;
  final $Res Function(_DuplicatePicture) _then;

/// Create a copy of DuplicatePicture
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? key = null,Object? rgba = null,Object? width = null,Object? height = null,}) {
  return _then(_DuplicatePicture(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,rgba: null == rgba ? _self.rgba : rgba // ignore: cast_nullable_to_non_nullable
as Uint8List,width: null == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as int,height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as int,
  ));
}


}

/// @nodoc
mixin _$DuplicatesStatusInfo {

 bool get loaded; bool get refreshing; bool get running; bool get forced; String? get heldReason; PlatformInt64? get progressDone; PlatformInt64? get progressTotal; String? get error;
/// Create a copy of DuplicatesStatusInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicatesStatusInfoCopyWith<DuplicatesStatusInfo> get copyWith => _$DuplicatesStatusInfoCopyWithImpl<DuplicatesStatusInfo>(this as DuplicatesStatusInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicatesStatusInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicatesStatusInfo&&(identical(other.loaded, _this.loaded) || other.loaded == _this.loaded)&&(identical(other.refreshing, _this.refreshing) || other.refreshing == _this.refreshing)&&(identical(other.running, _this.running) || other.running == _this.running)&&(identical(other.forced, _this.forced) || other.forced == _this.forced)&&(identical(other.heldReason, _this.heldReason) || other.heldReason == _this.heldReason)&&(identical(other.progressDone, _this.progressDone) || other.progressDone == _this.progressDone)&&(identical(other.progressTotal, _this.progressTotal) || other.progressTotal == _this.progressTotal)&&(identical(other.error, _this.error) || other.error == _this.error));
}


@override
int get hashCode {
  final _this = this as DuplicatesStatusInfo;
  return Object.hash(runtimeType,_this.loaded,_this.refreshing,_this.running,_this.forced,_this.heldReason,_this.progressDone,_this.progressTotal,_this.error);
}

@override
String toString() {
  final _this = this as DuplicatesStatusInfo;
  return 'DuplicatesStatusInfo(loaded: ${_this.loaded}, refreshing: ${_this.refreshing}, running: ${_this.running}, forced: ${_this.forced}, heldReason: ${_this.heldReason}, progressDone: ${_this.progressDone}, progressTotal: ${_this.progressTotal}, error: ${_this.error})';
}


}

/// @nodoc
abstract mixin class $DuplicatesStatusInfoCopyWith<$Res>  {
  factory $DuplicatesStatusInfoCopyWith(DuplicatesStatusInfo value, $Res Function(DuplicatesStatusInfo) _then) = _$DuplicatesStatusInfoCopyWithImpl;
@useResult
$Res call({
 bool loaded, bool refreshing, bool running, bool forced, String? heldReason, PlatformInt64? progressDone, PlatformInt64? progressTotal, String? error
});




}
/// @nodoc
class _$DuplicatesStatusInfoCopyWithImpl<$Res>
    implements $DuplicatesStatusInfoCopyWith<$Res> {
  _$DuplicatesStatusInfoCopyWithImpl(this._self, this._then);

  final DuplicatesStatusInfo _self;
  final $Res Function(DuplicatesStatusInfo) _then;

/// Create a copy of DuplicatesStatusInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? loaded = null,Object? refreshing = null,Object? running = null,Object? forced = null,Object? heldReason = freezed,Object? progressDone = freezed,Object? progressTotal = freezed,Object? error = freezed,}) {
  return _then(DuplicatesStatusInfo(
loaded: null == loaded ? _self.loaded : loaded // ignore: cast_nullable_to_non_nullable
as bool,refreshing: null == refreshing ? _self.refreshing : refreshing // ignore: cast_nullable_to_non_nullable
as bool,running: null == running ? _self.running : running // ignore: cast_nullable_to_non_nullable
as bool,forced: null == forced ? _self.forced : forced // ignore: cast_nullable_to_non_nullable
as bool,heldReason: freezed == heldReason ? _self.heldReason : heldReason // ignore: cast_nullable_to_non_nullable
as String?,progressDone: freezed == progressDone ? _self.progressDone : progressDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressTotal: freezed == progressTotal ? _self.progressTotal : progressTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [DuplicatesStatusInfo].
extension DuplicatesStatusInfoPatterns on DuplicatesStatusInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicatesStatusInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicatesStatusInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicatesStatusInfo value)  $default,){
final _that = this;
switch (_that) {
case _DuplicatesStatusInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicatesStatusInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicatesStatusInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( bool loaded,  bool refreshing,  bool running,  bool forced,  String? heldReason,  PlatformInt64? progressDone,  PlatformInt64? progressTotal,  String? error)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicatesStatusInfo() when $default != null:
return $default(_that.loaded,_that.refreshing,_that.running,_that.forced,_that.heldReason,_that.progressDone,_that.progressTotal,_that.error);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( bool loaded,  bool refreshing,  bool running,  bool forced,  String? heldReason,  PlatformInt64? progressDone,  PlatformInt64? progressTotal,  String? error)  $default,) {final _that = this;
switch (_that) {
case _DuplicatesStatusInfo():
return $default(_that.loaded,_that.refreshing,_that.running,_that.forced,_that.heldReason,_that.progressDone,_that.progressTotal,_that.error);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( bool loaded,  bool refreshing,  bool running,  bool forced,  String? heldReason,  PlatformInt64? progressDone,  PlatformInt64? progressTotal,  String? error)?  $default,) {final _that = this;
switch (_that) {
case _DuplicatesStatusInfo() when $default != null:
return $default(_that.loaded,_that.refreshing,_that.running,_that.forced,_that.heldReason,_that.progressDone,_that.progressTotal,_that.error);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicatesStatusInfo implements DuplicatesStatusInfo {
  const _DuplicatesStatusInfo({required this.loaded, required this.refreshing, required this.running, required this.forced, this.heldReason, this.progressDone, this.progressTotal, this.error});
  

@override final  bool loaded;
@override final  bool refreshing;
@override final  bool running;
@override final  bool forced;
@override final  String? heldReason;
@override final  PlatformInt64? progressDone;
@override final  PlatformInt64? progressTotal;
@override final  String? error;

/// Create a copy of DuplicatesStatusInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicatesStatusInfoCopyWith<_DuplicatesStatusInfo> get copyWith => __$DuplicatesStatusInfoCopyWithImpl<_DuplicatesStatusInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicatesStatusInfo&&(identical(other.loaded, loaded) || other.loaded == loaded)&&(identical(other.refreshing, refreshing) || other.refreshing == refreshing)&&(identical(other.running, running) || other.running == running)&&(identical(other.forced, forced) || other.forced == forced)&&(identical(other.heldReason, heldReason) || other.heldReason == heldReason)&&(identical(other.progressDone, progressDone) || other.progressDone == progressDone)&&(identical(other.progressTotal, progressTotal) || other.progressTotal == progressTotal)&&(identical(other.error, error) || other.error == error));
}


@override
int get hashCode {
    return Object.hash(runtimeType,loaded,refreshing,running,forced,heldReason,progressDone,progressTotal,error);
}

@override
String toString() {
    return 'DuplicatesStatusInfo(loaded: $loaded, refreshing: $refreshing, running: $running, forced: $forced, heldReason: $heldReason, progressDone: $progressDone, progressTotal: $progressTotal, error: $error)';
}


}

/// @nodoc
abstract mixin class _$DuplicatesStatusInfoCopyWith<$Res> implements $DuplicatesStatusInfoCopyWith<$Res> {
  factory _$DuplicatesStatusInfoCopyWith(_DuplicatesStatusInfo value, $Res Function(_DuplicatesStatusInfo) _then) = __$DuplicatesStatusInfoCopyWithImpl;
@override @useResult
$Res call({
 bool loaded, bool refreshing, bool running, bool forced, String? heldReason, PlatformInt64? progressDone, PlatformInt64? progressTotal, String? error
});




}
/// @nodoc
class __$DuplicatesStatusInfoCopyWithImpl<$Res>
    implements _$DuplicatesStatusInfoCopyWith<$Res> {
  __$DuplicatesStatusInfoCopyWithImpl(this._self, this._then);

  final _DuplicatesStatusInfo _self;
  final $Res Function(_DuplicatesStatusInfo) _then;

/// Create a copy of DuplicatesStatusInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? loaded = null,Object? refreshing = null,Object? running = null,Object? forced = null,Object? heldReason = freezed,Object? progressDone = freezed,Object? progressTotal = freezed,Object? error = freezed,}) {
  return _then(_DuplicatesStatusInfo(
loaded: null == loaded ? _self.loaded : loaded // ignore: cast_nullable_to_non_nullable
as bool,refreshing: null == refreshing ? _self.refreshing : refreshing // ignore: cast_nullable_to_non_nullable
as bool,running: null == running ? _self.running : running // ignore: cast_nullable_to_non_nullable
as bool,forced: null == forced ? _self.forced : forced // ignore: cast_nullable_to_non_nullable
as bool,heldReason: freezed == heldReason ? _self.heldReason : heldReason // ignore: cast_nullable_to_non_nullable
as String?,progressDone: freezed == progressDone ? _self.progressDone : progressDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressTotal: freezed == progressTotal ? _self.progressTotal : progressTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$DuplicatesTotalsInfo {

 DuplicateKindTotals get exact; DuplicateKindTotals get duplicates; DuplicateKindTotals get similar; PlatformInt64 get groups; PlatformInt64 get bytes; PlatformInt64 get backlog;
/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$DuplicatesTotalsInfoCopyWith<DuplicatesTotalsInfo> get copyWith => _$DuplicatesTotalsInfoCopyWithImpl<DuplicatesTotalsInfo>(this as DuplicatesTotalsInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as DuplicatesTotalsInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is DuplicatesTotalsInfo&&(identical(other.exact, _this.exact) || other.exact == _this.exact)&&(identical(other.duplicates, _this.duplicates) || other.duplicates == _this.duplicates)&&(identical(other.similar, _this.similar) || other.similar == _this.similar)&&(identical(other.groups, _this.groups) || other.groups == _this.groups)&&(identical(other.bytes, _this.bytes) || other.bytes == _this.bytes)&&(identical(other.backlog, _this.backlog) || other.backlog == _this.backlog));
}


@override
int get hashCode {
  final _this = this as DuplicatesTotalsInfo;
  return Object.hash(runtimeType,_this.exact,_this.duplicates,_this.similar,_this.groups,_this.bytes,_this.backlog);
}

@override
String toString() {
  final _this = this as DuplicatesTotalsInfo;
  return 'DuplicatesTotalsInfo(exact: ${_this.exact}, duplicates: ${_this.duplicates}, similar: ${_this.similar}, groups: ${_this.groups}, bytes: ${_this.bytes}, backlog: ${_this.backlog})';
}


}

/// @nodoc
abstract mixin class $DuplicatesTotalsInfoCopyWith<$Res>  {
  factory $DuplicatesTotalsInfoCopyWith(DuplicatesTotalsInfo value, $Res Function(DuplicatesTotalsInfo) _then) = _$DuplicatesTotalsInfoCopyWithImpl;
@useResult
$Res call({
 DuplicateKindTotals exact, DuplicateKindTotals duplicates, DuplicateKindTotals similar, PlatformInt64 groups, PlatformInt64 bytes, PlatformInt64 backlog
});


$DuplicateKindTotalsCopyWith<$Res> get exact;$DuplicateKindTotalsCopyWith<$Res> get duplicates;$DuplicateKindTotalsCopyWith<$Res> get similar;

}
/// @nodoc
class _$DuplicatesTotalsInfoCopyWithImpl<$Res>
    implements $DuplicatesTotalsInfoCopyWith<$Res> {
  _$DuplicatesTotalsInfoCopyWithImpl(this._self, this._then);

  final DuplicatesTotalsInfo _self;
  final $Res Function(DuplicatesTotalsInfo) _then;

/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? exact = null,Object? duplicates = null,Object? similar = null,Object? groups = null,Object? bytes = null,Object? backlog = null,}) {
  return _then(DuplicatesTotalsInfo(
exact: null == exact ? _self.exact : exact // ignore: cast_nullable_to_non_nullable
as DuplicateKindTotals,duplicates: null == duplicates ? _self.duplicates : duplicates // ignore: cast_nullable_to_non_nullable
as DuplicateKindTotals,similar: null == similar ? _self.similar : similar // ignore: cast_nullable_to_non_nullable
as DuplicateKindTotals,groups: null == groups ? _self.groups : groups // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,backlog: null == backlog ? _self.backlog : backlog // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}
/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$DuplicateKindTotalsCopyWith<$Res> get exact {
  
  return $DuplicateKindTotalsCopyWith<$Res>(_self.exact, (value) {
    return _then(_self.copyWith(exact: value));
  });
}/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$DuplicateKindTotalsCopyWith<$Res> get duplicates {
  
  return $DuplicateKindTotalsCopyWith<$Res>(_self.duplicates, (value) {
    return _then(_self.copyWith(duplicates: value));
  });
}/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$DuplicateKindTotalsCopyWith<$Res> get similar {
  
  return $DuplicateKindTotalsCopyWith<$Res>(_self.similar, (value) {
    return _then(_self.copyWith(similar: value));
  });
}
}


/// Adds pattern-matching-related methods to [DuplicatesTotalsInfo].
extension DuplicatesTotalsInfoPatterns on DuplicatesTotalsInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _DuplicatesTotalsInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _DuplicatesTotalsInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _DuplicatesTotalsInfo value)  $default,){
final _that = this;
switch (_that) {
case _DuplicatesTotalsInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _DuplicatesTotalsInfo value)?  $default,){
final _that = this;
switch (_that) {
case _DuplicatesTotalsInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( DuplicateKindTotals exact,  DuplicateKindTotals duplicates,  DuplicateKindTotals similar,  PlatformInt64 groups,  PlatformInt64 bytes,  PlatformInt64 backlog)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _DuplicatesTotalsInfo() when $default != null:
return $default(_that.exact,_that.duplicates,_that.similar,_that.groups,_that.bytes,_that.backlog);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( DuplicateKindTotals exact,  DuplicateKindTotals duplicates,  DuplicateKindTotals similar,  PlatformInt64 groups,  PlatformInt64 bytes,  PlatformInt64 backlog)  $default,) {final _that = this;
switch (_that) {
case _DuplicatesTotalsInfo():
return $default(_that.exact,_that.duplicates,_that.similar,_that.groups,_that.bytes,_that.backlog);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( DuplicateKindTotals exact,  DuplicateKindTotals duplicates,  DuplicateKindTotals similar,  PlatformInt64 groups,  PlatformInt64 bytes,  PlatformInt64 backlog)?  $default,) {final _that = this;
switch (_that) {
case _DuplicatesTotalsInfo() when $default != null:
return $default(_that.exact,_that.duplicates,_that.similar,_that.groups,_that.bytes,_that.backlog);case _:
  return null;

}
}

}

/// @nodoc


class _DuplicatesTotalsInfo implements DuplicatesTotalsInfo {
  const _DuplicatesTotalsInfo({required this.exact, required this.duplicates, required this.similar, required this.groups, required this.bytes, required this.backlog});
  

@override final  DuplicateKindTotals exact;
@override final  DuplicateKindTotals duplicates;
@override final  DuplicateKindTotals similar;
@override final  PlatformInt64 groups;
@override final  PlatformInt64 bytes;
@override final  PlatformInt64 backlog;

/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$DuplicatesTotalsInfoCopyWith<_DuplicatesTotalsInfo> get copyWith => __$DuplicatesTotalsInfoCopyWithImpl<_DuplicatesTotalsInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _DuplicatesTotalsInfo&&(identical(other.exact, exact) || other.exact == exact)&&(identical(other.duplicates, duplicates) || other.duplicates == duplicates)&&(identical(other.similar, similar) || other.similar == similar)&&(identical(other.groups, groups) || other.groups == groups)&&(identical(other.bytes, bytes) || other.bytes == bytes)&&(identical(other.backlog, backlog) || other.backlog == backlog));
}


@override
int get hashCode {
    return Object.hash(runtimeType,exact,duplicates,similar,groups,bytes,backlog);
}

@override
String toString() {
    return 'DuplicatesTotalsInfo(exact: $exact, duplicates: $duplicates, similar: $similar, groups: $groups, bytes: $bytes, backlog: $backlog)';
}


}

/// @nodoc
abstract mixin class _$DuplicatesTotalsInfoCopyWith<$Res> implements $DuplicatesTotalsInfoCopyWith<$Res> {
  factory _$DuplicatesTotalsInfoCopyWith(_DuplicatesTotalsInfo value, $Res Function(_DuplicatesTotalsInfo) _then) = __$DuplicatesTotalsInfoCopyWithImpl;
@override @useResult
$Res call({
 DuplicateKindTotals exact, DuplicateKindTotals duplicates, DuplicateKindTotals similar, PlatformInt64 groups, PlatformInt64 bytes, PlatformInt64 backlog
});


@override $DuplicateKindTotalsCopyWith<$Res> get exact;@override $DuplicateKindTotalsCopyWith<$Res> get duplicates;@override $DuplicateKindTotalsCopyWith<$Res> get similar;

}
/// @nodoc
class __$DuplicatesTotalsInfoCopyWithImpl<$Res>
    implements _$DuplicatesTotalsInfoCopyWith<$Res> {
  __$DuplicatesTotalsInfoCopyWithImpl(this._self, this._then);

  final _DuplicatesTotalsInfo _self;
  final $Res Function(_DuplicatesTotalsInfo) _then;

/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? exact = null,Object? duplicates = null,Object? similar = null,Object? groups = null,Object? bytes = null,Object? backlog = null,}) {
  return _then(_DuplicatesTotalsInfo(
exact: null == exact ? _self.exact : exact // ignore: cast_nullable_to_non_nullable
as DuplicateKindTotals,duplicates: null == duplicates ? _self.duplicates : duplicates // ignore: cast_nullable_to_non_nullable
as DuplicateKindTotals,similar: null == similar ? _self.similar : similar // ignore: cast_nullable_to_non_nullable
as DuplicateKindTotals,groups: null == groups ? _self.groups : groups // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,backlog: null == backlog ? _self.backlog : backlog // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$DuplicateKindTotalsCopyWith<$Res> get exact {
  
  return $DuplicateKindTotalsCopyWith<$Res>(_self.exact, (value) {
    return _then(_self.copyWith(exact: value));
  });
}/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$DuplicateKindTotalsCopyWith<$Res> get duplicates {
  
  return $DuplicateKindTotalsCopyWith<$Res>(_self.duplicates, (value) {
    return _then(_self.copyWith(duplicates: value));
  });
}/// Create a copy of DuplicatesTotalsInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$DuplicateKindTotalsCopyWith<$Res> get similar {
  
  return $DuplicateKindTotalsCopyWith<$Res>(_self.similar, (value) {
    return _then(_self.copyWith(similar: value));
  });
}
}

/// @nodoc
mixin _$EulaInfo {

 int get version; String get title; List<EulaSection> get sections;
/// Create a copy of EulaInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EulaInfoCopyWith<EulaInfo> get copyWith => _$EulaInfoCopyWithImpl<EulaInfo>(this as EulaInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as EulaInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is EulaInfo&&(identical(other.version, _this.version) || other.version == _this.version)&&(identical(other.title, _this.title) || other.title == _this.title)&&const DeepCollectionEquality().equals(other.sections, _this.sections));
}


@override
int get hashCode {
  final _this = this as EulaInfo;
  return Object.hash(runtimeType,_this.version,_this.title,const DeepCollectionEquality().hash(_this.sections));
}

@override
String toString() {
  final _this = this as EulaInfo;
  return 'EulaInfo(version: ${_this.version}, title: ${_this.title}, sections: ${_this.sections})';
}


}

/// @nodoc
abstract mixin class $EulaInfoCopyWith<$Res>  {
  factory $EulaInfoCopyWith(EulaInfo value, $Res Function(EulaInfo) _then) = _$EulaInfoCopyWithImpl;
@useResult
$Res call({
 int version, String title, List<EulaSection> sections
});




}
/// @nodoc
class _$EulaInfoCopyWithImpl<$Res>
    implements $EulaInfoCopyWith<$Res> {
  _$EulaInfoCopyWithImpl(this._self, this._then);

  final EulaInfo _self;
  final $Res Function(EulaInfo) _then;

/// Create a copy of EulaInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? version = null,Object? title = null,Object? sections = null,}) {
  return _then(EulaInfo(
version: null == version ? _self.version : version // ignore: cast_nullable_to_non_nullable
as int,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,sections: null == sections ? _self.sections : sections // ignore: cast_nullable_to_non_nullable
as List<EulaSection>,
  ));
}

}


/// Adds pattern-matching-related methods to [EulaInfo].
extension EulaInfoPatterns on EulaInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _EulaInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _EulaInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _EulaInfo value)  $default,){
final _that = this;
switch (_that) {
case _EulaInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _EulaInfo value)?  $default,){
final _that = this;
switch (_that) {
case _EulaInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( int version,  String title,  List<EulaSection> sections)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _EulaInfo() when $default != null:
return $default(_that.version,_that.title,_that.sections);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( int version,  String title,  List<EulaSection> sections)  $default,) {final _that = this;
switch (_that) {
case _EulaInfo():
return $default(_that.version,_that.title,_that.sections);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( int version,  String title,  List<EulaSection> sections)?  $default,) {final _that = this;
switch (_that) {
case _EulaInfo() when $default != null:
return $default(_that.version,_that.title,_that.sections);case _:
  return null;

}
}

}

/// @nodoc


class _EulaInfo implements EulaInfo {
  const _EulaInfo({required this.version, required this.title, required  List<EulaSection> sections}): _sections = sections;
  

@override final  int version;
@override final  String title;
 final  List<EulaSection> _sections;
@override List<EulaSection> get sections {
  if (_sections is EqualUnmodifiableListView) return _sections;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_sections);
}


/// Create a copy of EulaInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$EulaInfoCopyWith<_EulaInfo> get copyWith => __$EulaInfoCopyWithImpl<_EulaInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _EulaInfo&&(identical(other.version, version) || other.version == version)&&(identical(other.title, title) || other.title == title)&&const DeepCollectionEquality().equals(other.sections, _sections));
}


@override
int get hashCode {
    return Object.hash(runtimeType,version,title,const DeepCollectionEquality().hash(_sections));
}

@override
String toString() {
    return 'EulaInfo(version: $version, title: $title, sections: $sections)';
}


}

/// @nodoc
abstract mixin class _$EulaInfoCopyWith<$Res> implements $EulaInfoCopyWith<$Res> {
  factory _$EulaInfoCopyWith(_EulaInfo value, $Res Function(_EulaInfo) _then) = __$EulaInfoCopyWithImpl;
@override @useResult
$Res call({
 int version, String title, List<EulaSection> sections
});




}
/// @nodoc
class __$EulaInfoCopyWithImpl<$Res>
    implements _$EulaInfoCopyWith<$Res> {
  __$EulaInfoCopyWithImpl(this._self, this._then);

  final _EulaInfo _self;
  final $Res Function(_EulaInfo) _then;

/// Create a copy of EulaInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? version = null,Object? title = null,Object? sections = null,}) {
  return _then(_EulaInfo(
version: null == version ? _self.version : version // ignore: cast_nullable_to_non_nullable
as int,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,sections: null == sections ? _self._sections : sections // ignore: cast_nullable_to_non_nullable
as List<EulaSection>,
  ));
}


}

/// @nodoc
mixin _$EulaSection {

 String get heading; List<String> get paragraphs;
/// Create a copy of EulaSection
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EulaSectionCopyWith<EulaSection> get copyWith => _$EulaSectionCopyWithImpl<EulaSection>(this as EulaSection, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as EulaSection;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is EulaSection&&(identical(other.heading, _this.heading) || other.heading == _this.heading)&&const DeepCollectionEquality().equals(other.paragraphs, _this.paragraphs));
}


@override
int get hashCode {
  final _this = this as EulaSection;
  return Object.hash(runtimeType,_this.heading,const DeepCollectionEquality().hash(_this.paragraphs));
}

@override
String toString() {
  final _this = this as EulaSection;
  return 'EulaSection(heading: ${_this.heading}, paragraphs: ${_this.paragraphs})';
}


}

/// @nodoc
abstract mixin class $EulaSectionCopyWith<$Res>  {
  factory $EulaSectionCopyWith(EulaSection value, $Res Function(EulaSection) _then) = _$EulaSectionCopyWithImpl;
@useResult
$Res call({
 String heading, List<String> paragraphs
});




}
/// @nodoc
class _$EulaSectionCopyWithImpl<$Res>
    implements $EulaSectionCopyWith<$Res> {
  _$EulaSectionCopyWithImpl(this._self, this._then);

  final EulaSection _self;
  final $Res Function(EulaSection) _then;

/// Create a copy of EulaSection
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? heading = null,Object? paragraphs = null,}) {
  return _then(EulaSection(
heading: null == heading ? _self.heading : heading // ignore: cast_nullable_to_non_nullable
as String,paragraphs: null == paragraphs ? _self.paragraphs : paragraphs // ignore: cast_nullable_to_non_nullable
as List<String>,
  ));
}

}


/// Adds pattern-matching-related methods to [EulaSection].
extension EulaSectionPatterns on EulaSection {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _EulaSection value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _EulaSection() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _EulaSection value)  $default,){
final _that = this;
switch (_that) {
case _EulaSection():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _EulaSection value)?  $default,){
final _that = this;
switch (_that) {
case _EulaSection() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String heading,  List<String> paragraphs)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _EulaSection() when $default != null:
return $default(_that.heading,_that.paragraphs);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String heading,  List<String> paragraphs)  $default,) {final _that = this;
switch (_that) {
case _EulaSection():
return $default(_that.heading,_that.paragraphs);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String heading,  List<String> paragraphs)?  $default,) {final _that = this;
switch (_that) {
case _EulaSection() when $default != null:
return $default(_that.heading,_that.paragraphs);case _:
  return null;

}
}

}

/// @nodoc


class _EulaSection implements EulaSection {
  const _EulaSection({required this.heading, required  List<String> paragraphs}): _paragraphs = paragraphs;
  

@override final  String heading;
 final  List<String> _paragraphs;
@override List<String> get paragraphs {
  if (_paragraphs is EqualUnmodifiableListView) return _paragraphs;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_paragraphs);
}


/// Create a copy of EulaSection
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$EulaSectionCopyWith<_EulaSection> get copyWith => __$EulaSectionCopyWithImpl<_EulaSection>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _EulaSection&&(identical(other.heading, heading) || other.heading == heading)&&const DeepCollectionEquality().equals(other.paragraphs, _paragraphs));
}


@override
int get hashCode {
    return Object.hash(runtimeType,heading,const DeepCollectionEquality().hash(_paragraphs));
}

@override
String toString() {
    return 'EulaSection(heading: $heading, paragraphs: $paragraphs)';
}


}

/// @nodoc
abstract mixin class _$EulaSectionCopyWith<$Res> implements $EulaSectionCopyWith<$Res> {
  factory _$EulaSectionCopyWith(_EulaSection value, $Res Function(_EulaSection) _then) = __$EulaSectionCopyWithImpl;
@override @useResult
$Res call({
 String heading, List<String> paragraphs
});




}
/// @nodoc
class __$EulaSectionCopyWithImpl<$Res>
    implements _$EulaSectionCopyWith<$Res> {
  __$EulaSectionCopyWithImpl(this._self, this._then);

  final _EulaSection _self;
  final $Res Function(_EulaSection) _then;

/// Create a copy of EulaSection
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? heading = null,Object? paragraphs = null,}) {
  return _then(_EulaSection(
heading: null == heading ? _self.heading : heading // ignore: cast_nullable_to_non_nullable
as String,paragraphs: null == paragraphs ? _self._paragraphs : paragraphs // ignore: cast_nullable_to_non_nullable
as List<String>,
  ));
}


}

/// @nodoc
mixin _$EventGroupInfo {

 String get kind; String get title; String? get from; String? get to; List<VersionChangeInfo> get changes;
/// Create a copy of EventGroupInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EventGroupInfoCopyWith<EventGroupInfo> get copyWith => _$EventGroupInfoCopyWithImpl<EventGroupInfo>(this as EventGroupInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as EventGroupInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is EventGroupInfo&&(identical(other.kind, _this.kind) || other.kind == _this.kind)&&(identical(other.title, _this.title) || other.title == _this.title)&&(identical(other.from, _this.from) || other.from == _this.from)&&(identical(other.to, _this.to) || other.to == _this.to)&&const DeepCollectionEquality().equals(other.changes, _this.changes));
}


@override
int get hashCode {
  final _this = this as EventGroupInfo;
  return Object.hash(runtimeType,_this.kind,_this.title,_this.from,_this.to,const DeepCollectionEquality().hash(_this.changes));
}

@override
String toString() {
  final _this = this as EventGroupInfo;
  return 'EventGroupInfo(kind: ${_this.kind}, title: ${_this.title}, from: ${_this.from}, to: ${_this.to}, changes: ${_this.changes})';
}


}

/// @nodoc
abstract mixin class $EventGroupInfoCopyWith<$Res>  {
  factory $EventGroupInfoCopyWith(EventGroupInfo value, $Res Function(EventGroupInfo) _then) = _$EventGroupInfoCopyWithImpl;
@useResult
$Res call({
 String kind, String title, String? from, String? to, List<VersionChangeInfo> changes
});




}
/// @nodoc
class _$EventGroupInfoCopyWithImpl<$Res>
    implements $EventGroupInfoCopyWith<$Res> {
  _$EventGroupInfoCopyWithImpl(this._self, this._then);

  final EventGroupInfo _self;
  final $Res Function(EventGroupInfo) _then;

/// Create a copy of EventGroupInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? kind = null,Object? title = null,Object? from = freezed,Object? to = freezed,Object? changes = null,}) {
  return _then(EventGroupInfo(
kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,from: freezed == from ? _self.from : from // ignore: cast_nullable_to_non_nullable
as String?,to: freezed == to ? _self.to : to // ignore: cast_nullable_to_non_nullable
as String?,changes: null == changes ? _self.changes : changes // ignore: cast_nullable_to_non_nullable
as List<VersionChangeInfo>,
  ));
}

}


/// Adds pattern-matching-related methods to [EventGroupInfo].
extension EventGroupInfoPatterns on EventGroupInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _EventGroupInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _EventGroupInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _EventGroupInfo value)  $default,){
final _that = this;
switch (_that) {
case _EventGroupInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _EventGroupInfo value)?  $default,){
final _that = this;
switch (_that) {
case _EventGroupInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String kind,  String title,  String? from,  String? to,  List<VersionChangeInfo> changes)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _EventGroupInfo() when $default != null:
return $default(_that.kind,_that.title,_that.from,_that.to,_that.changes);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String kind,  String title,  String? from,  String? to,  List<VersionChangeInfo> changes)  $default,) {final _that = this;
switch (_that) {
case _EventGroupInfo():
return $default(_that.kind,_that.title,_that.from,_that.to,_that.changes);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String kind,  String title,  String? from,  String? to,  List<VersionChangeInfo> changes)?  $default,) {final _that = this;
switch (_that) {
case _EventGroupInfo() when $default != null:
return $default(_that.kind,_that.title,_that.from,_that.to,_that.changes);case _:
  return null;

}
}

}

/// @nodoc


class _EventGroupInfo implements EventGroupInfo {
  const _EventGroupInfo({required this.kind, required this.title, this.from, this.to, required  List<VersionChangeInfo> changes}): _changes = changes;
  

@override final  String kind;
@override final  String title;
@override final  String? from;
@override final  String? to;
 final  List<VersionChangeInfo> _changes;
@override List<VersionChangeInfo> get changes {
  if (_changes is EqualUnmodifiableListView) return _changes;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_changes);
}


/// Create a copy of EventGroupInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$EventGroupInfoCopyWith<_EventGroupInfo> get copyWith => __$EventGroupInfoCopyWithImpl<_EventGroupInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _EventGroupInfo&&(identical(other.kind, kind) || other.kind == kind)&&(identical(other.title, title) || other.title == title)&&(identical(other.from, from) || other.from == from)&&(identical(other.to, to) || other.to == to)&&const DeepCollectionEquality().equals(other.changes, _changes));
}


@override
int get hashCode {
    return Object.hash(runtimeType,kind,title,from,to,const DeepCollectionEquality().hash(_changes));
}

@override
String toString() {
    return 'EventGroupInfo(kind: $kind, title: $title, from: $from, to: $to, changes: $changes)';
}


}

/// @nodoc
abstract mixin class _$EventGroupInfoCopyWith<$Res> implements $EventGroupInfoCopyWith<$Res> {
  factory _$EventGroupInfoCopyWith(_EventGroupInfo value, $Res Function(_EventGroupInfo) _then) = __$EventGroupInfoCopyWithImpl;
@override @useResult
$Res call({
 String kind, String title, String? from, String? to, List<VersionChangeInfo> changes
});




}
/// @nodoc
class __$EventGroupInfoCopyWithImpl<$Res>
    implements _$EventGroupInfoCopyWith<$Res> {
  __$EventGroupInfoCopyWithImpl(this._self, this._then);

  final _EventGroupInfo _self;
  final $Res Function(_EventGroupInfo) _then;

/// Create a copy of EventGroupInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? kind = null,Object? title = null,Object? from = freezed,Object? to = freezed,Object? changes = null,}) {
  return _then(_EventGroupInfo(
kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,from: freezed == from ? _self.from : from // ignore: cast_nullable_to_non_nullable
as String?,to: freezed == to ? _self.to : to // ignore: cast_nullable_to_non_nullable
as String?,changes: null == changes ? _self._changes : changes // ignore: cast_nullable_to_non_nullable
as List<VersionChangeInfo>,
  ));
}


}

/// @nodoc
mixin _$FaceAnalysisInfo {

 String get model; PlatformInt64 get width; PlatformInt64 get height; List<DetectedFaceInfo> get faces;
/// Create a copy of FaceAnalysisInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$FaceAnalysisInfoCopyWith<FaceAnalysisInfo> get copyWith => _$FaceAnalysisInfoCopyWithImpl<FaceAnalysisInfo>(this as FaceAnalysisInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as FaceAnalysisInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is FaceAnalysisInfo&&(identical(other.model, _this.model) || other.model == _this.model)&&(identical(other.width, _this.width) || other.width == _this.width)&&(identical(other.height, _this.height) || other.height == _this.height)&&const DeepCollectionEquality().equals(other.faces, _this.faces));
}


@override
int get hashCode {
  final _this = this as FaceAnalysisInfo;
  return Object.hash(runtimeType,_this.model,_this.width,_this.height,const DeepCollectionEquality().hash(_this.faces));
}

@override
String toString() {
  final _this = this as FaceAnalysisInfo;
  return 'FaceAnalysisInfo(model: ${_this.model}, width: ${_this.width}, height: ${_this.height}, faces: ${_this.faces})';
}


}

/// @nodoc
abstract mixin class $FaceAnalysisInfoCopyWith<$Res>  {
  factory $FaceAnalysisInfoCopyWith(FaceAnalysisInfo value, $Res Function(FaceAnalysisInfo) _then) = _$FaceAnalysisInfoCopyWithImpl;
@useResult
$Res call({
 String model, PlatformInt64 width, PlatformInt64 height, List<DetectedFaceInfo> faces
});




}
/// @nodoc
class _$FaceAnalysisInfoCopyWithImpl<$Res>
    implements $FaceAnalysisInfoCopyWith<$Res> {
  _$FaceAnalysisInfoCopyWithImpl(this._self, this._then);

  final FaceAnalysisInfo _self;
  final $Res Function(FaceAnalysisInfo) _then;

/// Create a copy of FaceAnalysisInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? model = null,Object? width = null,Object? height = null,Object? faces = null,}) {
  return _then(FaceAnalysisInfo(
model: null == model ? _self.model : model // ignore: cast_nullable_to_non_nullable
as String,width: null == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as PlatformInt64,height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as PlatformInt64,faces: null == faces ? _self.faces : faces // ignore: cast_nullable_to_non_nullable
as List<DetectedFaceInfo>,
  ));
}

}


/// Adds pattern-matching-related methods to [FaceAnalysisInfo].
extension FaceAnalysisInfoPatterns on FaceAnalysisInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _FaceAnalysisInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _FaceAnalysisInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _FaceAnalysisInfo value)  $default,){
final _that = this;
switch (_that) {
case _FaceAnalysisInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _FaceAnalysisInfo value)?  $default,){
final _that = this;
switch (_that) {
case _FaceAnalysisInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String model,  PlatformInt64 width,  PlatformInt64 height,  List<DetectedFaceInfo> faces)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _FaceAnalysisInfo() when $default != null:
return $default(_that.model,_that.width,_that.height,_that.faces);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String model,  PlatformInt64 width,  PlatformInt64 height,  List<DetectedFaceInfo> faces)  $default,) {final _that = this;
switch (_that) {
case _FaceAnalysisInfo():
return $default(_that.model,_that.width,_that.height,_that.faces);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String model,  PlatformInt64 width,  PlatformInt64 height,  List<DetectedFaceInfo> faces)?  $default,) {final _that = this;
switch (_that) {
case _FaceAnalysisInfo() when $default != null:
return $default(_that.model,_that.width,_that.height,_that.faces);case _:
  return null;

}
}

}

/// @nodoc


class _FaceAnalysisInfo implements FaceAnalysisInfo {
  const _FaceAnalysisInfo({required this.model, required this.width, required this.height, required  List<DetectedFaceInfo> faces}): _faces = faces;
  

@override final  String model;
@override final  PlatformInt64 width;
@override final  PlatformInt64 height;
 final  List<DetectedFaceInfo> _faces;
@override List<DetectedFaceInfo> get faces {
  if (_faces is EqualUnmodifiableListView) return _faces;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_faces);
}


/// Create a copy of FaceAnalysisInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$FaceAnalysisInfoCopyWith<_FaceAnalysisInfo> get copyWith => __$FaceAnalysisInfoCopyWithImpl<_FaceAnalysisInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _FaceAnalysisInfo&&(identical(other.model, model) || other.model == model)&&(identical(other.width, width) || other.width == width)&&(identical(other.height, height) || other.height == height)&&const DeepCollectionEquality().equals(other.faces, _faces));
}


@override
int get hashCode {
    return Object.hash(runtimeType,model,width,height,const DeepCollectionEquality().hash(_faces));
}

@override
String toString() {
    return 'FaceAnalysisInfo(model: $model, width: $width, height: $height, faces: $faces)';
}


}

/// @nodoc
abstract mixin class _$FaceAnalysisInfoCopyWith<$Res> implements $FaceAnalysisInfoCopyWith<$Res> {
  factory _$FaceAnalysisInfoCopyWith(_FaceAnalysisInfo value, $Res Function(_FaceAnalysisInfo) _then) = __$FaceAnalysisInfoCopyWithImpl;
@override @useResult
$Res call({
 String model, PlatformInt64 width, PlatformInt64 height, List<DetectedFaceInfo> faces
});




}
/// @nodoc
class __$FaceAnalysisInfoCopyWithImpl<$Res>
    implements _$FaceAnalysisInfoCopyWith<$Res> {
  __$FaceAnalysisInfoCopyWithImpl(this._self, this._then);

  final _FaceAnalysisInfo _self;
  final $Res Function(_FaceAnalysisInfo) _then;

/// Create a copy of FaceAnalysisInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? model = null,Object? width = null,Object? height = null,Object? faces = null,}) {
  return _then(_FaceAnalysisInfo(
model: null == model ? _self.model : model // ignore: cast_nullable_to_non_nullable
as String,width: null == width ? _self.width : width // ignore: cast_nullable_to_non_nullable
as PlatformInt64,height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as PlatformInt64,faces: null == faces ? _self._faces : faces // ignore: cast_nullable_to_non_nullable
as List<DetectedFaceInfo>,
  ));
}


}

/// @nodoc
mixin _$GeoBoundsInfo {

 double get south; double get west; double get north; double get east;
/// Create a copy of GeoBoundsInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GeoBoundsInfoCopyWith<GeoBoundsInfo> get copyWith => _$GeoBoundsInfoCopyWithImpl<GeoBoundsInfo>(this as GeoBoundsInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as GeoBoundsInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GeoBoundsInfo&&(identical(other.south, _this.south) || other.south == _this.south)&&(identical(other.west, _this.west) || other.west == _this.west)&&(identical(other.north, _this.north) || other.north == _this.north)&&(identical(other.east, _this.east) || other.east == _this.east));
}


@override
int get hashCode {
  final _this = this as GeoBoundsInfo;
  return Object.hash(runtimeType,_this.south,_this.west,_this.north,_this.east);
}

@override
String toString() {
  final _this = this as GeoBoundsInfo;
  return 'GeoBoundsInfo(south: ${_this.south}, west: ${_this.west}, north: ${_this.north}, east: ${_this.east})';
}


}

/// @nodoc
abstract mixin class $GeoBoundsInfoCopyWith<$Res>  {
  factory $GeoBoundsInfoCopyWith(GeoBoundsInfo value, $Res Function(GeoBoundsInfo) _then) = _$GeoBoundsInfoCopyWithImpl;
@useResult
$Res call({
 double south, double west, double north, double east
});




}
/// @nodoc
class _$GeoBoundsInfoCopyWithImpl<$Res>
    implements $GeoBoundsInfoCopyWith<$Res> {
  _$GeoBoundsInfoCopyWithImpl(this._self, this._then);

  final GeoBoundsInfo _self;
  final $Res Function(GeoBoundsInfo) _then;

/// Create a copy of GeoBoundsInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? south = null,Object? west = null,Object? north = null,Object? east = null,}) {
  return _then(GeoBoundsInfo(
south: null == south ? _self.south : south // ignore: cast_nullable_to_non_nullable
as double,west: null == west ? _self.west : west // ignore: cast_nullable_to_non_nullable
as double,north: null == north ? _self.north : north // ignore: cast_nullable_to_non_nullable
as double,east: null == east ? _self.east : east // ignore: cast_nullable_to_non_nullable
as double,
  ));
}

}


/// Adds pattern-matching-related methods to [GeoBoundsInfo].
extension GeoBoundsInfoPatterns on GeoBoundsInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _GeoBoundsInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _GeoBoundsInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _GeoBoundsInfo value)  $default,){
final _that = this;
switch (_that) {
case _GeoBoundsInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _GeoBoundsInfo value)?  $default,){
final _that = this;
switch (_that) {
case _GeoBoundsInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( double south,  double west,  double north,  double east)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _GeoBoundsInfo() when $default != null:
return $default(_that.south,_that.west,_that.north,_that.east);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( double south,  double west,  double north,  double east)  $default,) {final _that = this;
switch (_that) {
case _GeoBoundsInfo():
return $default(_that.south,_that.west,_that.north,_that.east);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( double south,  double west,  double north,  double east)?  $default,) {final _that = this;
switch (_that) {
case _GeoBoundsInfo() when $default != null:
return $default(_that.south,_that.west,_that.north,_that.east);case _:
  return null;

}
}

}

/// @nodoc


class _GeoBoundsInfo implements GeoBoundsInfo {
  const _GeoBoundsInfo({required this.south, required this.west, required this.north, required this.east});
  

@override final  double south;
@override final  double west;
@override final  double north;
@override final  double east;

/// Create a copy of GeoBoundsInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$GeoBoundsInfoCopyWith<_GeoBoundsInfo> get copyWith => __$GeoBoundsInfoCopyWithImpl<_GeoBoundsInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _GeoBoundsInfo&&(identical(other.south, south) || other.south == south)&&(identical(other.west, west) || other.west == west)&&(identical(other.north, north) || other.north == north)&&(identical(other.east, east) || other.east == east));
}


@override
int get hashCode {
    return Object.hash(runtimeType,south,west,north,east);
}

@override
String toString() {
    return 'GeoBoundsInfo(south: $south, west: $west, north: $north, east: $east)';
}


}

/// @nodoc
abstract mixin class _$GeoBoundsInfoCopyWith<$Res> implements $GeoBoundsInfoCopyWith<$Res> {
  factory _$GeoBoundsInfoCopyWith(_GeoBoundsInfo value, $Res Function(_GeoBoundsInfo) _then) = __$GeoBoundsInfoCopyWithImpl;
@override @useResult
$Res call({
 double south, double west, double north, double east
});




}
/// @nodoc
class __$GeoBoundsInfoCopyWithImpl<$Res>
    implements _$GeoBoundsInfoCopyWith<$Res> {
  __$GeoBoundsInfoCopyWithImpl(this._self, this._then);

  final _GeoBoundsInfo _self;
  final $Res Function(_GeoBoundsInfo) _then;

/// Create a copy of GeoBoundsInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? south = null,Object? west = null,Object? north = null,Object? east = null,}) {
  return _then(_GeoBoundsInfo(
south: null == south ? _self.south : south // ignore: cast_nullable_to_non_nullable
as double,west: null == west ? _self.west : west // ignore: cast_nullable_to_non_nullable
as double,north: null == north ? _self.north : north // ignore: cast_nullable_to_non_nullable
as double,east: null == east ? _self.east : east // ignore: cast_nullable_to_non_nullable
as double,
  ));
}


}

/// @nodoc
mixin _$GeoClusterInfo {

 PlatformInt64 get count; double get latitude; double get longitude; PhotoInfo get cover;
/// Create a copy of GeoClusterInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GeoClusterInfoCopyWith<GeoClusterInfo> get copyWith => _$GeoClusterInfoCopyWithImpl<GeoClusterInfo>(this as GeoClusterInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as GeoClusterInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GeoClusterInfo&&(identical(other.count, _this.count) || other.count == _this.count)&&(identical(other.latitude, _this.latitude) || other.latitude == _this.latitude)&&(identical(other.longitude, _this.longitude) || other.longitude == _this.longitude)&&(identical(other.cover, _this.cover) || other.cover == _this.cover));
}


@override
int get hashCode {
  final _this = this as GeoClusterInfo;
  return Object.hash(runtimeType,_this.count,_this.latitude,_this.longitude,_this.cover);
}

@override
String toString() {
  final _this = this as GeoClusterInfo;
  return 'GeoClusterInfo(count: ${_this.count}, latitude: ${_this.latitude}, longitude: ${_this.longitude}, cover: ${_this.cover})';
}


}

/// @nodoc
abstract mixin class $GeoClusterInfoCopyWith<$Res>  {
  factory $GeoClusterInfoCopyWith(GeoClusterInfo value, $Res Function(GeoClusterInfo) _then) = _$GeoClusterInfoCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 count, double latitude, double longitude, PhotoInfo cover
});


$PhotoInfoCopyWith<$Res> get cover;

}
/// @nodoc
class _$GeoClusterInfoCopyWithImpl<$Res>
    implements $GeoClusterInfoCopyWith<$Res> {
  _$GeoClusterInfoCopyWithImpl(this._self, this._then);

  final GeoClusterInfo _self;
  final $Res Function(GeoClusterInfo) _then;

/// Create a copy of GeoClusterInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? count = null,Object? latitude = null,Object? longitude = null,Object? cover = null,}) {
  return _then(GeoClusterInfo(
count: null == count ? _self.count : count // ignore: cast_nullable_to_non_nullable
as PlatformInt64,latitude: null == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double,longitude: null == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double,cover: null == cover ? _self.cover : cover // ignore: cast_nullable_to_non_nullable
as PhotoInfo,
  ));
}
/// Create a copy of GeoClusterInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$PhotoInfoCopyWith<$Res> get cover {
  
  return $PhotoInfoCopyWith<$Res>(_self.cover, (value) {
    return _then(_self.copyWith(cover: value));
  });
}
}


/// Adds pattern-matching-related methods to [GeoClusterInfo].
extension GeoClusterInfoPatterns on GeoClusterInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _GeoClusterInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _GeoClusterInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _GeoClusterInfo value)  $default,){
final _that = this;
switch (_that) {
case _GeoClusterInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _GeoClusterInfo value)?  $default,){
final _that = this;
switch (_that) {
case _GeoClusterInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 count,  double latitude,  double longitude,  PhotoInfo cover)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _GeoClusterInfo() when $default != null:
return $default(_that.count,_that.latitude,_that.longitude,_that.cover);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 count,  double latitude,  double longitude,  PhotoInfo cover)  $default,) {final _that = this;
switch (_that) {
case _GeoClusterInfo():
return $default(_that.count,_that.latitude,_that.longitude,_that.cover);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 count,  double latitude,  double longitude,  PhotoInfo cover)?  $default,) {final _that = this;
switch (_that) {
case _GeoClusterInfo() when $default != null:
return $default(_that.count,_that.latitude,_that.longitude,_that.cover);case _:
  return null;

}
}

}

/// @nodoc


class _GeoClusterInfo implements GeoClusterInfo {
  const _GeoClusterInfo({required this.count, required this.latitude, required this.longitude, required this.cover});
  

@override final  PlatformInt64 count;
@override final  double latitude;
@override final  double longitude;
@override final  PhotoInfo cover;

/// Create a copy of GeoClusterInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$GeoClusterInfoCopyWith<_GeoClusterInfo> get copyWith => __$GeoClusterInfoCopyWithImpl<_GeoClusterInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _GeoClusterInfo&&(identical(other.count, count) || other.count == count)&&(identical(other.latitude, latitude) || other.latitude == latitude)&&(identical(other.longitude, longitude) || other.longitude == longitude)&&(identical(other.cover, cover) || other.cover == cover));
}


@override
int get hashCode {
    return Object.hash(runtimeType,count,latitude,longitude,cover);
}

@override
String toString() {
    return 'GeoClusterInfo(count: $count, latitude: $latitude, longitude: $longitude, cover: $cover)';
}


}

/// @nodoc
abstract mixin class _$GeoClusterInfoCopyWith<$Res> implements $GeoClusterInfoCopyWith<$Res> {
  factory _$GeoClusterInfoCopyWith(_GeoClusterInfo value, $Res Function(_GeoClusterInfo) _then) = __$GeoClusterInfoCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 count, double latitude, double longitude, PhotoInfo cover
});


@override $PhotoInfoCopyWith<$Res> get cover;

}
/// @nodoc
class __$GeoClusterInfoCopyWithImpl<$Res>
    implements _$GeoClusterInfoCopyWith<$Res> {
  __$GeoClusterInfoCopyWithImpl(this._self, this._then);

  final _GeoClusterInfo _self;
  final $Res Function(_GeoClusterInfo) _then;

/// Create a copy of GeoClusterInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? count = null,Object? latitude = null,Object? longitude = null,Object? cover = null,}) {
  return _then(_GeoClusterInfo(
count: null == count ? _self.count : count // ignore: cast_nullable_to_non_nullable
as PlatformInt64,latitude: null == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double,longitude: null == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double,cover: null == cover ? _self.cover : cover // ignore: cast_nullable_to_non_nullable
as PhotoInfo,
  ));
}

/// Create a copy of GeoClusterInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$PhotoInfoCopyWith<$Res> get cover {
  
  return $PhotoInfoCopyWith<$Res>(_self.cover, (value) {
    return _then(_self.copyWith(cover: value));
  });
}
}

/// @nodoc
mixin _$GridLayout {

 double get height; List<GridSection> get sections;
/// Create a copy of GridLayout
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GridLayoutCopyWith<GridLayout> get copyWith => _$GridLayoutCopyWithImpl<GridLayout>(this as GridLayout, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as GridLayout;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GridLayout&&(identical(other.height, _this.height) || other.height == _this.height)&&const DeepCollectionEquality().equals(other.sections, _this.sections));
}


@override
int get hashCode {
  final _this = this as GridLayout;
  return Object.hash(runtimeType,_this.height,const DeepCollectionEquality().hash(_this.sections));
}

@override
String toString() {
  final _this = this as GridLayout;
  return 'GridLayout(height: ${_this.height}, sections: ${_this.sections})';
}


}

/// @nodoc
abstract mixin class $GridLayoutCopyWith<$Res>  {
  factory $GridLayoutCopyWith(GridLayout value, $Res Function(GridLayout) _then) = _$GridLayoutCopyWithImpl;
@useResult
$Res call({
 double height, List<GridSection> sections
});




}
/// @nodoc
class _$GridLayoutCopyWithImpl<$Res>
    implements $GridLayoutCopyWith<$Res> {
  _$GridLayoutCopyWithImpl(this._self, this._then);

  final GridLayout _self;
  final $Res Function(GridLayout) _then;

/// Create a copy of GridLayout
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? height = null,Object? sections = null,}) {
  return _then(GridLayout(
height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as double,sections: null == sections ? _self.sections : sections // ignore: cast_nullable_to_non_nullable
as List<GridSection>,
  ));
}

}


/// Adds pattern-matching-related methods to [GridLayout].
extension GridLayoutPatterns on GridLayout {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _GridLayout value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _GridLayout() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _GridLayout value)  $default,){
final _that = this;
switch (_that) {
case _GridLayout():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _GridLayout value)?  $default,){
final _that = this;
switch (_that) {
case _GridLayout() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( double height,  List<GridSection> sections)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _GridLayout() when $default != null:
return $default(_that.height,_that.sections);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( double height,  List<GridSection> sections)  $default,) {final _that = this;
switch (_that) {
case _GridLayout():
return $default(_that.height,_that.sections);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( double height,  List<GridSection> sections)?  $default,) {final _that = this;
switch (_that) {
case _GridLayout() when $default != null:
return $default(_that.height,_that.sections);case _:
  return null;

}
}

}

/// @nodoc


class _GridLayout implements GridLayout {
  const _GridLayout({required this.height, required  List<GridSection> sections}): _sections = sections;
  

@override final  double height;
 final  List<GridSection> _sections;
@override List<GridSection> get sections {
  if (_sections is EqualUnmodifiableListView) return _sections;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_sections);
}


/// Create a copy of GridLayout
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$GridLayoutCopyWith<_GridLayout> get copyWith => __$GridLayoutCopyWithImpl<_GridLayout>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _GridLayout&&(identical(other.height, height) || other.height == height)&&const DeepCollectionEquality().equals(other.sections, _sections));
}


@override
int get hashCode {
    return Object.hash(runtimeType,height,const DeepCollectionEquality().hash(_sections));
}

@override
String toString() {
    return 'GridLayout(height: $height, sections: $sections)';
}


}

/// @nodoc
abstract mixin class _$GridLayoutCopyWith<$Res> implements $GridLayoutCopyWith<$Res> {
  factory _$GridLayoutCopyWith(_GridLayout value, $Res Function(_GridLayout) _then) = __$GridLayoutCopyWithImpl;
@override @useResult
$Res call({
 double height, List<GridSection> sections
});




}
/// @nodoc
class __$GridLayoutCopyWithImpl<$Res>
    implements _$GridLayoutCopyWith<$Res> {
  __$GridLayoutCopyWithImpl(this._self, this._then);

  final _GridLayout _self;
  final $Res Function(_GridLayout) _then;

/// Create a copy of GridLayout
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? height = null,Object? sections = null,}) {
  return _then(_GridLayout(
height: null == height ? _self.height : height // ignore: cast_nullable_to_non_nullable
as double,sections: null == sections ? _self._sections : sections // ignore: cast_nullable_to_non_nullable
as List<GridSection>,
  ));
}


}

/// @nodoc
mixin _$GridSection {

 String get title; PlatformInt64 get start; PlatformInt64 get len; double get top;
/// Create a copy of GridSection
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GridSectionCopyWith<GridSection> get copyWith => _$GridSectionCopyWithImpl<GridSection>(this as GridSection, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as GridSection;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GridSection&&(identical(other.title, _this.title) || other.title == _this.title)&&(identical(other.start, _this.start) || other.start == _this.start)&&(identical(other.len, _this.len) || other.len == _this.len)&&(identical(other.top, _this.top) || other.top == _this.top));
}


@override
int get hashCode {
  final _this = this as GridSection;
  return Object.hash(runtimeType,_this.title,_this.start,_this.len,_this.top);
}

@override
String toString() {
  final _this = this as GridSection;
  return 'GridSection(title: ${_this.title}, start: ${_this.start}, len: ${_this.len}, top: ${_this.top})';
}


}

/// @nodoc
abstract mixin class $GridSectionCopyWith<$Res>  {
  factory $GridSectionCopyWith(GridSection value, $Res Function(GridSection) _then) = _$GridSectionCopyWithImpl;
@useResult
$Res call({
 String title, PlatformInt64 start, PlatformInt64 len, double top
});




}
/// @nodoc
class _$GridSectionCopyWithImpl<$Res>
    implements $GridSectionCopyWith<$Res> {
  _$GridSectionCopyWithImpl(this._self, this._then);

  final GridSection _self;
  final $Res Function(GridSection) _then;

/// Create a copy of GridSection
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? title = null,Object? start = null,Object? len = null,Object? top = null,}) {
  return _then(GridSection(
title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,start: null == start ? _self.start : start // ignore: cast_nullable_to_non_nullable
as PlatformInt64,len: null == len ? _self.len : len // ignore: cast_nullable_to_non_nullable
as PlatformInt64,top: null == top ? _self.top : top // ignore: cast_nullable_to_non_nullable
as double,
  ));
}

}


/// Adds pattern-matching-related methods to [GridSection].
extension GridSectionPatterns on GridSection {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _GridSection value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _GridSection() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _GridSection value)  $default,){
final _that = this;
switch (_that) {
case _GridSection():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _GridSection value)?  $default,){
final _that = this;
switch (_that) {
case _GridSection() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String title,  PlatformInt64 start,  PlatformInt64 len,  double top)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _GridSection() when $default != null:
return $default(_that.title,_that.start,_that.len,_that.top);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String title,  PlatformInt64 start,  PlatformInt64 len,  double top)  $default,) {final _that = this;
switch (_that) {
case _GridSection():
return $default(_that.title,_that.start,_that.len,_that.top);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String title,  PlatformInt64 start,  PlatformInt64 len,  double top)?  $default,) {final _that = this;
switch (_that) {
case _GridSection() when $default != null:
return $default(_that.title,_that.start,_that.len,_that.top);case _:
  return null;

}
}

}

/// @nodoc


class _GridSection implements GridSection {
  const _GridSection({required this.title, required this.start, required this.len, required this.top});
  

@override final  String title;
@override final  PlatformInt64 start;
@override final  PlatformInt64 len;
@override final  double top;

/// Create a copy of GridSection
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$GridSectionCopyWith<_GridSection> get copyWith => __$GridSectionCopyWithImpl<_GridSection>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _GridSection&&(identical(other.title, title) || other.title == title)&&(identical(other.start, start) || other.start == start)&&(identical(other.len, len) || other.len == len)&&(identical(other.top, top) || other.top == top));
}


@override
int get hashCode {
    return Object.hash(runtimeType,title,start,len,top);
}

@override
String toString() {
    return 'GridSection(title: $title, start: $start, len: $len, top: $top)';
}


}

/// @nodoc
abstract mixin class _$GridSectionCopyWith<$Res> implements $GridSectionCopyWith<$Res> {
  factory _$GridSectionCopyWith(_GridSection value, $Res Function(_GridSection) _then) = __$GridSectionCopyWithImpl;
@override @useResult
$Res call({
 String title, PlatformInt64 start, PlatformInt64 len, double top
});




}
/// @nodoc
class __$GridSectionCopyWithImpl<$Res>
    implements _$GridSectionCopyWith<$Res> {
  __$GridSectionCopyWithImpl(this._self, this._then);

  final _GridSection _self;
  final $Res Function(_GridSection) _then;

/// Create a copy of GridSection
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? title = null,Object? start = null,Object? len = null,Object? top = null,}) {
  return _then(_GridSection(
title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,start: null == start ? _self.start : start // ignore: cast_nullable_to_non_nullable
as PlatformInt64,len: null == len ? _self.len : len // ignore: cast_nullable_to_non_nullable
as PlatformInt64,top: null == top ? _self.top : top // ignore: cast_nullable_to_non_nullable
as double,
  ));
}


}

/// @nodoc
mixin _$HistoryPageInfo {

 List<CommitInfo> get commits; String? get nextCursor; PlatformInt64 get covered; PlatformInt64 get total; String? get headRoot;
/// Create a copy of HistoryPageInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$HistoryPageInfoCopyWith<HistoryPageInfo> get copyWith => _$HistoryPageInfoCopyWithImpl<HistoryPageInfo>(this as HistoryPageInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as HistoryPageInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is HistoryPageInfo&&const DeepCollectionEquality().equals(other.commits, _this.commits)&&(identical(other.nextCursor, _this.nextCursor) || other.nextCursor == _this.nextCursor)&&(identical(other.covered, _this.covered) || other.covered == _this.covered)&&(identical(other.total, _this.total) || other.total == _this.total)&&(identical(other.headRoot, _this.headRoot) || other.headRoot == _this.headRoot));
}


@override
int get hashCode {
  final _this = this as HistoryPageInfo;
  return Object.hash(runtimeType,const DeepCollectionEquality().hash(_this.commits),_this.nextCursor,_this.covered,_this.total,_this.headRoot);
}

@override
String toString() {
  final _this = this as HistoryPageInfo;
  return 'HistoryPageInfo(commits: ${_this.commits}, nextCursor: ${_this.nextCursor}, covered: ${_this.covered}, total: ${_this.total}, headRoot: ${_this.headRoot})';
}


}

/// @nodoc
abstract mixin class $HistoryPageInfoCopyWith<$Res>  {
  factory $HistoryPageInfoCopyWith(HistoryPageInfo value, $Res Function(HistoryPageInfo) _then) = _$HistoryPageInfoCopyWithImpl;
@useResult
$Res call({
 List<CommitInfo> commits, String? nextCursor, PlatformInt64 covered, PlatformInt64 total, String? headRoot
});




}
/// @nodoc
class _$HistoryPageInfoCopyWithImpl<$Res>
    implements $HistoryPageInfoCopyWith<$Res> {
  _$HistoryPageInfoCopyWithImpl(this._self, this._then);

  final HistoryPageInfo _self;
  final $Res Function(HistoryPageInfo) _then;

/// Create a copy of HistoryPageInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? commits = null,Object? nextCursor = freezed,Object? covered = null,Object? total = null,Object? headRoot = freezed,}) {
  return _then(HistoryPageInfo(
commits: null == commits ? _self.commits : commits // ignore: cast_nullable_to_non_nullable
as List<CommitInfo>,nextCursor: freezed == nextCursor ? _self.nextCursor : nextCursor // ignore: cast_nullable_to_non_nullable
as String?,covered: null == covered ? _self.covered : covered // ignore: cast_nullable_to_non_nullable
as PlatformInt64,total: null == total ? _self.total : total // ignore: cast_nullable_to_non_nullable
as PlatformInt64,headRoot: freezed == headRoot ? _self.headRoot : headRoot // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [HistoryPageInfo].
extension HistoryPageInfoPatterns on HistoryPageInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _HistoryPageInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _HistoryPageInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _HistoryPageInfo value)  $default,){
final _that = this;
switch (_that) {
case _HistoryPageInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _HistoryPageInfo value)?  $default,){
final _that = this;
switch (_that) {
case _HistoryPageInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( List<CommitInfo> commits,  String? nextCursor,  PlatformInt64 covered,  PlatformInt64 total,  String? headRoot)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _HistoryPageInfo() when $default != null:
return $default(_that.commits,_that.nextCursor,_that.covered,_that.total,_that.headRoot);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( List<CommitInfo> commits,  String? nextCursor,  PlatformInt64 covered,  PlatformInt64 total,  String? headRoot)  $default,) {final _that = this;
switch (_that) {
case _HistoryPageInfo():
return $default(_that.commits,_that.nextCursor,_that.covered,_that.total,_that.headRoot);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( List<CommitInfo> commits,  String? nextCursor,  PlatformInt64 covered,  PlatformInt64 total,  String? headRoot)?  $default,) {final _that = this;
switch (_that) {
case _HistoryPageInfo() when $default != null:
return $default(_that.commits,_that.nextCursor,_that.covered,_that.total,_that.headRoot);case _:
  return null;

}
}

}

/// @nodoc


class _HistoryPageInfo implements HistoryPageInfo {
  const _HistoryPageInfo({required  List<CommitInfo> commits, this.nextCursor, required this.covered, required this.total, this.headRoot}): _commits = commits;
  

 final  List<CommitInfo> _commits;
@override List<CommitInfo> get commits {
  if (_commits is EqualUnmodifiableListView) return _commits;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_commits);
}

@override final  String? nextCursor;
@override final  PlatformInt64 covered;
@override final  PlatformInt64 total;
@override final  String? headRoot;

/// Create a copy of HistoryPageInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$HistoryPageInfoCopyWith<_HistoryPageInfo> get copyWith => __$HistoryPageInfoCopyWithImpl<_HistoryPageInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _HistoryPageInfo&&const DeepCollectionEquality().equals(other.commits, _commits)&&(identical(other.nextCursor, nextCursor) || other.nextCursor == nextCursor)&&(identical(other.covered, covered) || other.covered == covered)&&(identical(other.total, total) || other.total == total)&&(identical(other.headRoot, headRoot) || other.headRoot == headRoot));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_commits),nextCursor,covered,total,headRoot);
}

@override
String toString() {
    return 'HistoryPageInfo(commits: $commits, nextCursor: $nextCursor, covered: $covered, total: $total, headRoot: $headRoot)';
}


}

/// @nodoc
abstract mixin class _$HistoryPageInfoCopyWith<$Res> implements $HistoryPageInfoCopyWith<$Res> {
  factory _$HistoryPageInfoCopyWith(_HistoryPageInfo value, $Res Function(_HistoryPageInfo) _then) = __$HistoryPageInfoCopyWithImpl;
@override @useResult
$Res call({
 List<CommitInfo> commits, String? nextCursor, PlatformInt64 covered, PlatformInt64 total, String? headRoot
});




}
/// @nodoc
class __$HistoryPageInfoCopyWithImpl<$Res>
    implements _$HistoryPageInfoCopyWith<$Res> {
  __$HistoryPageInfoCopyWithImpl(this._self, this._then);

  final _HistoryPageInfo _self;
  final $Res Function(_HistoryPageInfo) _then;

/// Create a copy of HistoryPageInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? commits = null,Object? nextCursor = freezed,Object? covered = null,Object? total = null,Object? headRoot = freezed,}) {
  return _then(_HistoryPageInfo(
commits: null == commits ? _self._commits : commits // ignore: cast_nullable_to_non_nullable
as List<CommitInfo>,nextCursor: freezed == nextCursor ? _self.nextCursor : nextCursor // ignore: cast_nullable_to_non_nullable
as String?,covered: null == covered ? _self.covered : covered // ignore: cast_nullable_to_non_nullable
as PlatformInt64,total: null == total ? _self.total : total // ignore: cast_nullable_to_non_nullable
as PlatformInt64,headRoot: freezed == headRoot ? _self.headRoot : headRoot // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$ImmichAlbumInfo {

 String get id; String get name; PlatformInt64 get assetCount;
/// Create a copy of ImmichAlbumInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImmichAlbumInfoCopyWith<ImmichAlbumInfo> get copyWith => _$ImmichAlbumInfoCopyWithImpl<ImmichAlbumInfo>(this as ImmichAlbumInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImmichAlbumInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImmichAlbumInfo&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.name, _this.name) || other.name == _this.name)&&(identical(other.assetCount, _this.assetCount) || other.assetCount == _this.assetCount));
}


@override
int get hashCode {
  final _this = this as ImmichAlbumInfo;
  return Object.hash(runtimeType,_this.id,_this.name,_this.assetCount);
}

@override
String toString() {
  final _this = this as ImmichAlbumInfo;
  return 'ImmichAlbumInfo(id: ${_this.id}, name: ${_this.name}, assetCount: ${_this.assetCount})';
}


}

/// @nodoc
abstract mixin class $ImmichAlbumInfoCopyWith<$Res>  {
  factory $ImmichAlbumInfoCopyWith(ImmichAlbumInfo value, $Res Function(ImmichAlbumInfo) _then) = _$ImmichAlbumInfoCopyWithImpl;
@useResult
$Res call({
 String id, String name, PlatformInt64 assetCount
});




}
/// @nodoc
class _$ImmichAlbumInfoCopyWithImpl<$Res>
    implements $ImmichAlbumInfoCopyWith<$Res> {
  _$ImmichAlbumInfoCopyWithImpl(this._self, this._then);

  final ImmichAlbumInfo _self;
  final $Res Function(ImmichAlbumInfo) _then;

/// Create a copy of ImmichAlbumInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? id = null,Object? name = null,Object? assetCount = null,}) {
  return _then(ImmichAlbumInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,assetCount: null == assetCount ? _self.assetCount : assetCount // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [ImmichAlbumInfo].
extension ImmichAlbumInfoPatterns on ImmichAlbumInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImmichAlbumInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImmichAlbumInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImmichAlbumInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImmichAlbumInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImmichAlbumInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImmichAlbumInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String id,  String name,  PlatformInt64 assetCount)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImmichAlbumInfo() when $default != null:
return $default(_that.id,_that.name,_that.assetCount);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String id,  String name,  PlatformInt64 assetCount)  $default,) {final _that = this;
switch (_that) {
case _ImmichAlbumInfo():
return $default(_that.id,_that.name,_that.assetCount);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String id,  String name,  PlatformInt64 assetCount)?  $default,) {final _that = this;
switch (_that) {
case _ImmichAlbumInfo() when $default != null:
return $default(_that.id,_that.name,_that.assetCount);case _:
  return null;

}
}

}

/// @nodoc


class _ImmichAlbumInfo implements ImmichAlbumInfo {
  const _ImmichAlbumInfo({required this.id, required this.name, required this.assetCount});
  

@override final  String id;
@override final  String name;
@override final  PlatformInt64 assetCount;

/// Create a copy of ImmichAlbumInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImmichAlbumInfoCopyWith<_ImmichAlbumInfo> get copyWith => __$ImmichAlbumInfoCopyWithImpl<_ImmichAlbumInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImmichAlbumInfo&&(identical(other.id, id) || other.id == id)&&(identical(other.name, name) || other.name == name)&&(identical(other.assetCount, assetCount) || other.assetCount == assetCount));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,name,assetCount);
}

@override
String toString() {
    return 'ImmichAlbumInfo(id: $id, name: $name, assetCount: $assetCount)';
}


}

/// @nodoc
abstract mixin class _$ImmichAlbumInfoCopyWith<$Res> implements $ImmichAlbumInfoCopyWith<$Res> {
  factory _$ImmichAlbumInfoCopyWith(_ImmichAlbumInfo value, $Res Function(_ImmichAlbumInfo) _then) = __$ImmichAlbumInfoCopyWithImpl;
@override @useResult
$Res call({
 String id, String name, PlatformInt64 assetCount
});




}
/// @nodoc
class __$ImmichAlbumInfoCopyWithImpl<$Res>
    implements _$ImmichAlbumInfoCopyWith<$Res> {
  __$ImmichAlbumInfoCopyWithImpl(this._self, this._then);

  final _ImmichAlbumInfo _self;
  final $Res Function(_ImmichAlbumInfo) _then;

/// Create a copy of ImmichAlbumInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? name = null,Object? assetCount = null,}) {
  return _then(_ImmichAlbumInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,assetCount: null == assetCount ? _self.assetCount : assetCount // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$ImmichBeginInfo {

 String get serverUrl; bool get timeline; bool get archived; bool get locked; bool get albums; List<String>? get albumIds; List<String>? get albumNames; String? get pin; int get workers;
/// Create a copy of ImmichBeginInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImmichBeginInfoCopyWith<ImmichBeginInfo> get copyWith => _$ImmichBeginInfoCopyWithImpl<ImmichBeginInfo>(this as ImmichBeginInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImmichBeginInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImmichBeginInfo&&(identical(other.serverUrl, _this.serverUrl) || other.serverUrl == _this.serverUrl)&&(identical(other.timeline, _this.timeline) || other.timeline == _this.timeline)&&(identical(other.archived, _this.archived) || other.archived == _this.archived)&&(identical(other.locked, _this.locked) || other.locked == _this.locked)&&(identical(other.albums, _this.albums) || other.albums == _this.albums)&&const DeepCollectionEquality().equals(other.albumIds, _this.albumIds)&&const DeepCollectionEquality().equals(other.albumNames, _this.albumNames)&&(identical(other.pin, _this.pin) || other.pin == _this.pin)&&(identical(other.workers, _this.workers) || other.workers == _this.workers));
}


@override
int get hashCode {
  final _this = this as ImmichBeginInfo;
  return Object.hash(runtimeType,_this.serverUrl,_this.timeline,_this.archived,_this.locked,_this.albums,const DeepCollectionEquality().hash(_this.albumIds),const DeepCollectionEquality().hash(_this.albumNames),_this.pin,_this.workers);
}

@override
String toString() {
  final _this = this as ImmichBeginInfo;
  return 'ImmichBeginInfo(serverUrl: ${_this.serverUrl}, timeline: ${_this.timeline}, archived: ${_this.archived}, locked: ${_this.locked}, albums: ${_this.albums}, albumIds: ${_this.albumIds}, albumNames: ${_this.albumNames}, pin: ${_this.pin}, workers: ${_this.workers})';
}


}

/// @nodoc
abstract mixin class $ImmichBeginInfoCopyWith<$Res>  {
  factory $ImmichBeginInfoCopyWith(ImmichBeginInfo value, $Res Function(ImmichBeginInfo) _then) = _$ImmichBeginInfoCopyWithImpl;
@useResult
$Res call({
 String serverUrl, bool timeline, bool archived, bool locked, bool albums, List<String>? albumIds, List<String>? albumNames, String? pin, int workers
});




}
/// @nodoc
class _$ImmichBeginInfoCopyWithImpl<$Res>
    implements $ImmichBeginInfoCopyWith<$Res> {
  _$ImmichBeginInfoCopyWithImpl(this._self, this._then);

  final ImmichBeginInfo _self;
  final $Res Function(ImmichBeginInfo) _then;

/// Create a copy of ImmichBeginInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? serverUrl = null,Object? timeline = null,Object? archived = null,Object? locked = null,Object? albums = null,Object? albumIds = freezed,Object? albumNames = freezed,Object? pin = freezed,Object? workers = null,}) {
  return _then(ImmichBeginInfo(
serverUrl: null == serverUrl ? _self.serverUrl : serverUrl // ignore: cast_nullable_to_non_nullable
as String,timeline: null == timeline ? _self.timeline : timeline // ignore: cast_nullable_to_non_nullable
as bool,archived: null == archived ? _self.archived : archived // ignore: cast_nullable_to_non_nullable
as bool,locked: null == locked ? _self.locked : locked // ignore: cast_nullable_to_non_nullable
as bool,albums: null == albums ? _self.albums : albums // ignore: cast_nullable_to_non_nullable
as bool,albumIds: freezed == albumIds ? _self.albumIds : albumIds // ignore: cast_nullable_to_non_nullable
as List<String>?,albumNames: freezed == albumNames ? _self.albumNames : albumNames // ignore: cast_nullable_to_non_nullable
as List<String>?,pin: freezed == pin ? _self.pin : pin // ignore: cast_nullable_to_non_nullable
as String?,workers: null == workers ? _self.workers : workers // ignore: cast_nullable_to_non_nullable
as int,
  ));
}

}


/// Adds pattern-matching-related methods to [ImmichBeginInfo].
extension ImmichBeginInfoPatterns on ImmichBeginInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImmichBeginInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImmichBeginInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImmichBeginInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImmichBeginInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImmichBeginInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImmichBeginInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String serverUrl,  bool timeline,  bool archived,  bool locked,  bool albums,  List<String>? albumIds,  List<String>? albumNames,  String? pin,  int workers)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImmichBeginInfo() when $default != null:
return $default(_that.serverUrl,_that.timeline,_that.archived,_that.locked,_that.albums,_that.albumIds,_that.albumNames,_that.pin,_that.workers);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String serverUrl,  bool timeline,  bool archived,  bool locked,  bool albums,  List<String>? albumIds,  List<String>? albumNames,  String? pin,  int workers)  $default,) {final _that = this;
switch (_that) {
case _ImmichBeginInfo():
return $default(_that.serverUrl,_that.timeline,_that.archived,_that.locked,_that.albums,_that.albumIds,_that.albumNames,_that.pin,_that.workers);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String serverUrl,  bool timeline,  bool archived,  bool locked,  bool albums,  List<String>? albumIds,  List<String>? albumNames,  String? pin,  int workers)?  $default,) {final _that = this;
switch (_that) {
case _ImmichBeginInfo() when $default != null:
return $default(_that.serverUrl,_that.timeline,_that.archived,_that.locked,_that.albums,_that.albumIds,_that.albumNames,_that.pin,_that.workers);case _:
  return null;

}
}

}

/// @nodoc


class _ImmichBeginInfo implements ImmichBeginInfo {
  const _ImmichBeginInfo({required this.serverUrl, required this.timeline, required this.archived, required this.locked, required this.albums,  List<String>? albumIds,  List<String>? albumNames, this.pin, required this.workers}): _albumIds = albumIds,_albumNames = albumNames;
  

@override final  String serverUrl;
@override final  bool timeline;
@override final  bool archived;
@override final  bool locked;
@override final  bool albums;
 final  List<String>? _albumIds;
@override List<String>? get albumIds {
  final value = _albumIds;
  if (value == null) return null;
  if (_albumIds is EqualUnmodifiableListView) return _albumIds;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(value);
}

 final  List<String>? _albumNames;
@override List<String>? get albumNames {
  final value = _albumNames;
  if (value == null) return null;
  if (_albumNames is EqualUnmodifiableListView) return _albumNames;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(value);
}

@override final  String? pin;
@override final  int workers;

/// Create a copy of ImmichBeginInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImmichBeginInfoCopyWith<_ImmichBeginInfo> get copyWith => __$ImmichBeginInfoCopyWithImpl<_ImmichBeginInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImmichBeginInfo&&(identical(other.serverUrl, serverUrl) || other.serverUrl == serverUrl)&&(identical(other.timeline, timeline) || other.timeline == timeline)&&(identical(other.archived, archived) || other.archived == archived)&&(identical(other.locked, locked) || other.locked == locked)&&(identical(other.albums, albums) || other.albums == albums)&&const DeepCollectionEquality().equals(other.albumIds, _albumIds)&&const DeepCollectionEquality().equals(other.albumNames, _albumNames)&&(identical(other.pin, pin) || other.pin == pin)&&(identical(other.workers, workers) || other.workers == workers));
}


@override
int get hashCode {
    return Object.hash(runtimeType,serverUrl,timeline,archived,locked,albums,const DeepCollectionEquality().hash(_albumIds),const DeepCollectionEquality().hash(_albumNames),pin,workers);
}

@override
String toString() {
    return 'ImmichBeginInfo(serverUrl: $serverUrl, timeline: $timeline, archived: $archived, locked: $locked, albums: $albums, albumIds: $albumIds, albumNames: $albumNames, pin: $pin, workers: $workers)';
}


}

/// @nodoc
abstract mixin class _$ImmichBeginInfoCopyWith<$Res> implements $ImmichBeginInfoCopyWith<$Res> {
  factory _$ImmichBeginInfoCopyWith(_ImmichBeginInfo value, $Res Function(_ImmichBeginInfo) _then) = __$ImmichBeginInfoCopyWithImpl;
@override @useResult
$Res call({
 String serverUrl, bool timeline, bool archived, bool locked, bool albums, List<String>? albumIds, List<String>? albumNames, String? pin, int workers
});




}
/// @nodoc
class __$ImmichBeginInfoCopyWithImpl<$Res>
    implements _$ImmichBeginInfoCopyWith<$Res> {
  __$ImmichBeginInfoCopyWithImpl(this._self, this._then);

  final _ImmichBeginInfo _self;
  final $Res Function(_ImmichBeginInfo) _then;

/// Create a copy of ImmichBeginInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? serverUrl = null,Object? timeline = null,Object? archived = null,Object? locked = null,Object? albums = null,Object? albumIds = freezed,Object? albumNames = freezed,Object? pin = freezed,Object? workers = null,}) {
  return _then(_ImmichBeginInfo(
serverUrl: null == serverUrl ? _self.serverUrl : serverUrl // ignore: cast_nullable_to_non_nullable
as String,timeline: null == timeline ? _self.timeline : timeline // ignore: cast_nullable_to_non_nullable
as bool,archived: null == archived ? _self.archived : archived // ignore: cast_nullable_to_non_nullable
as bool,locked: null == locked ? _self.locked : locked // ignore: cast_nullable_to_non_nullable
as bool,albums: null == albums ? _self.albums : albums // ignore: cast_nullable_to_non_nullable
as bool,albumIds: freezed == albumIds ? _self._albumIds : albumIds // ignore: cast_nullable_to_non_nullable
as List<String>?,albumNames: freezed == albumNames ? _self._albumNames : albumNames // ignore: cast_nullable_to_non_nullable
as List<String>?,pin: freezed == pin ? _self.pin : pin // ignore: cast_nullable_to_non_nullable
as String?,workers: null == workers ? _self.workers : workers // ignore: cast_nullable_to_non_nullable
as int,
  ));
}


}

/// @nodoc
mixin _$ImmichConnectInfo {

 String get serverUrl; String get mode; String get apiKey; String get email; String get password; String? get pin;
/// Create a copy of ImmichConnectInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImmichConnectInfoCopyWith<ImmichConnectInfo> get copyWith => _$ImmichConnectInfoCopyWithImpl<ImmichConnectInfo>(this as ImmichConnectInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImmichConnectInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImmichConnectInfo&&(identical(other.serverUrl, _this.serverUrl) || other.serverUrl == _this.serverUrl)&&(identical(other.mode, _this.mode) || other.mode == _this.mode)&&(identical(other.apiKey, _this.apiKey) || other.apiKey == _this.apiKey)&&(identical(other.email, _this.email) || other.email == _this.email)&&(identical(other.password, _this.password) || other.password == _this.password)&&(identical(other.pin, _this.pin) || other.pin == _this.pin));
}


@override
int get hashCode {
  final _this = this as ImmichConnectInfo;
  return Object.hash(runtimeType,_this.serverUrl,_this.mode,_this.apiKey,_this.email,_this.password,_this.pin);
}

@override
String toString() {
  final _this = this as ImmichConnectInfo;
  return 'ImmichConnectInfo(serverUrl: ${_this.serverUrl}, mode: ${_this.mode}, apiKey: ${_this.apiKey}, email: ${_this.email}, password: ${_this.password}, pin: ${_this.pin})';
}


}

/// @nodoc
abstract mixin class $ImmichConnectInfoCopyWith<$Res>  {
  factory $ImmichConnectInfoCopyWith(ImmichConnectInfo value, $Res Function(ImmichConnectInfo) _then) = _$ImmichConnectInfoCopyWithImpl;
@useResult
$Res call({
 String serverUrl, String mode, String apiKey, String email, String password, String? pin
});




}
/// @nodoc
class _$ImmichConnectInfoCopyWithImpl<$Res>
    implements $ImmichConnectInfoCopyWith<$Res> {
  _$ImmichConnectInfoCopyWithImpl(this._self, this._then);

  final ImmichConnectInfo _self;
  final $Res Function(ImmichConnectInfo) _then;

/// Create a copy of ImmichConnectInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? serverUrl = null,Object? mode = null,Object? apiKey = null,Object? email = null,Object? password = null,Object? pin = freezed,}) {
  return _then(ImmichConnectInfo(
serverUrl: null == serverUrl ? _self.serverUrl : serverUrl // ignore: cast_nullable_to_non_nullable
as String,mode: null == mode ? _self.mode : mode // ignore: cast_nullable_to_non_nullable
as String,apiKey: null == apiKey ? _self.apiKey : apiKey // ignore: cast_nullable_to_non_nullable
as String,email: null == email ? _self.email : email // ignore: cast_nullable_to_non_nullable
as String,password: null == password ? _self.password : password // ignore: cast_nullable_to_non_nullable
as String,pin: freezed == pin ? _self.pin : pin // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [ImmichConnectInfo].
extension ImmichConnectInfoPatterns on ImmichConnectInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImmichConnectInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImmichConnectInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImmichConnectInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImmichConnectInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImmichConnectInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImmichConnectInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String serverUrl,  String mode,  String apiKey,  String email,  String password,  String? pin)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImmichConnectInfo() when $default != null:
return $default(_that.serverUrl,_that.mode,_that.apiKey,_that.email,_that.password,_that.pin);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String serverUrl,  String mode,  String apiKey,  String email,  String password,  String? pin)  $default,) {final _that = this;
switch (_that) {
case _ImmichConnectInfo():
return $default(_that.serverUrl,_that.mode,_that.apiKey,_that.email,_that.password,_that.pin);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String serverUrl,  String mode,  String apiKey,  String email,  String password,  String? pin)?  $default,) {final _that = this;
switch (_that) {
case _ImmichConnectInfo() when $default != null:
return $default(_that.serverUrl,_that.mode,_that.apiKey,_that.email,_that.password,_that.pin);case _:
  return null;

}
}

}

/// @nodoc


class _ImmichConnectInfo implements ImmichConnectInfo {
  const _ImmichConnectInfo({required this.serverUrl, required this.mode, required this.apiKey, required this.email, required this.password, this.pin});
  

@override final  String serverUrl;
@override final  String mode;
@override final  String apiKey;
@override final  String email;
@override final  String password;
@override final  String? pin;

/// Create a copy of ImmichConnectInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImmichConnectInfoCopyWith<_ImmichConnectInfo> get copyWith => __$ImmichConnectInfoCopyWithImpl<_ImmichConnectInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImmichConnectInfo&&(identical(other.serverUrl, serverUrl) || other.serverUrl == serverUrl)&&(identical(other.mode, mode) || other.mode == mode)&&(identical(other.apiKey, apiKey) || other.apiKey == apiKey)&&(identical(other.email, email) || other.email == email)&&(identical(other.password, password) || other.password == password)&&(identical(other.pin, pin) || other.pin == pin));
}


@override
int get hashCode {
    return Object.hash(runtimeType,serverUrl,mode,apiKey,email,password,pin);
}

@override
String toString() {
    return 'ImmichConnectInfo(serverUrl: $serverUrl, mode: $mode, apiKey: $apiKey, email: $email, password: $password, pin: $pin)';
}


}

/// @nodoc
abstract mixin class _$ImmichConnectInfoCopyWith<$Res> implements $ImmichConnectInfoCopyWith<$Res> {
  factory _$ImmichConnectInfoCopyWith(_ImmichConnectInfo value, $Res Function(_ImmichConnectInfo) _then) = __$ImmichConnectInfoCopyWithImpl;
@override @useResult
$Res call({
 String serverUrl, String mode, String apiKey, String email, String password, String? pin
});




}
/// @nodoc
class __$ImmichConnectInfoCopyWithImpl<$Res>
    implements _$ImmichConnectInfoCopyWith<$Res> {
  __$ImmichConnectInfoCopyWithImpl(this._self, this._then);

  final _ImmichConnectInfo _self;
  final $Res Function(_ImmichConnectInfo) _then;

/// Create a copy of ImmichConnectInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? serverUrl = null,Object? mode = null,Object? apiKey = null,Object? email = null,Object? password = null,Object? pin = freezed,}) {
  return _then(_ImmichConnectInfo(
serverUrl: null == serverUrl ? _self.serverUrl : serverUrl // ignore: cast_nullable_to_non_nullable
as String,mode: null == mode ? _self.mode : mode // ignore: cast_nullable_to_non_nullable
as String,apiKey: null == apiKey ? _self.apiKey : apiKey // ignore: cast_nullable_to_non_nullable
as String,email: null == email ? _self.email : email // ignore: cast_nullable_to_non_nullable
as String,password: null == password ? _self.password : password // ignore: cast_nullable_to_non_nullable
as String,pin: freezed == pin ? _self.pin : pin // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$ImmichSavedInfo {

 String get serverUrl; String get apiKey; String get email;
/// Create a copy of ImmichSavedInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImmichSavedInfoCopyWith<ImmichSavedInfo> get copyWith => _$ImmichSavedInfoCopyWithImpl<ImmichSavedInfo>(this as ImmichSavedInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImmichSavedInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImmichSavedInfo&&(identical(other.serverUrl, _this.serverUrl) || other.serverUrl == _this.serverUrl)&&(identical(other.apiKey, _this.apiKey) || other.apiKey == _this.apiKey)&&(identical(other.email, _this.email) || other.email == _this.email));
}


@override
int get hashCode {
  final _this = this as ImmichSavedInfo;
  return Object.hash(runtimeType,_this.serverUrl,_this.apiKey,_this.email);
}

@override
String toString() {
  final _this = this as ImmichSavedInfo;
  return 'ImmichSavedInfo(serverUrl: ${_this.serverUrl}, apiKey: ${_this.apiKey}, email: ${_this.email})';
}


}

/// @nodoc
abstract mixin class $ImmichSavedInfoCopyWith<$Res>  {
  factory $ImmichSavedInfoCopyWith(ImmichSavedInfo value, $Res Function(ImmichSavedInfo) _then) = _$ImmichSavedInfoCopyWithImpl;
@useResult
$Res call({
 String serverUrl, String apiKey, String email
});




}
/// @nodoc
class _$ImmichSavedInfoCopyWithImpl<$Res>
    implements $ImmichSavedInfoCopyWith<$Res> {
  _$ImmichSavedInfoCopyWithImpl(this._self, this._then);

  final ImmichSavedInfo _self;
  final $Res Function(ImmichSavedInfo) _then;

/// Create a copy of ImmichSavedInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? serverUrl = null,Object? apiKey = null,Object? email = null,}) {
  return _then(ImmichSavedInfo(
serverUrl: null == serverUrl ? _self.serverUrl : serverUrl // ignore: cast_nullable_to_non_nullable
as String,apiKey: null == apiKey ? _self.apiKey : apiKey // ignore: cast_nullable_to_non_nullable
as String,email: null == email ? _self.email : email // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [ImmichSavedInfo].
extension ImmichSavedInfoPatterns on ImmichSavedInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImmichSavedInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImmichSavedInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImmichSavedInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImmichSavedInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImmichSavedInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImmichSavedInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String serverUrl,  String apiKey,  String email)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImmichSavedInfo() when $default != null:
return $default(_that.serverUrl,_that.apiKey,_that.email);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String serverUrl,  String apiKey,  String email)  $default,) {final _that = this;
switch (_that) {
case _ImmichSavedInfo():
return $default(_that.serverUrl,_that.apiKey,_that.email);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String serverUrl,  String apiKey,  String email)?  $default,) {final _that = this;
switch (_that) {
case _ImmichSavedInfo() when $default != null:
return $default(_that.serverUrl,_that.apiKey,_that.email);case _:
  return null;

}
}

}

/// @nodoc


class _ImmichSavedInfo implements ImmichSavedInfo {
  const _ImmichSavedInfo({required this.serverUrl, required this.apiKey, required this.email});
  

@override final  String serverUrl;
@override final  String apiKey;
@override final  String email;

/// Create a copy of ImmichSavedInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImmichSavedInfoCopyWith<_ImmichSavedInfo> get copyWith => __$ImmichSavedInfoCopyWithImpl<_ImmichSavedInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImmichSavedInfo&&(identical(other.serverUrl, serverUrl) || other.serverUrl == serverUrl)&&(identical(other.apiKey, apiKey) || other.apiKey == apiKey)&&(identical(other.email, email) || other.email == email));
}


@override
int get hashCode {
    return Object.hash(runtimeType,serverUrl,apiKey,email);
}

@override
String toString() {
    return 'ImmichSavedInfo(serverUrl: $serverUrl, apiKey: $apiKey, email: $email)';
}


}

/// @nodoc
abstract mixin class _$ImmichSavedInfoCopyWith<$Res> implements $ImmichSavedInfoCopyWith<$Res> {
  factory _$ImmichSavedInfoCopyWith(_ImmichSavedInfo value, $Res Function(_ImmichSavedInfo) _then) = __$ImmichSavedInfoCopyWithImpl;
@override @useResult
$Res call({
 String serverUrl, String apiKey, String email
});




}
/// @nodoc
class __$ImmichSavedInfoCopyWithImpl<$Res>
    implements _$ImmichSavedInfoCopyWith<$Res> {
  __$ImmichSavedInfoCopyWithImpl(this._self, this._then);

  final _ImmichSavedInfo _self;
  final $Res Function(_ImmichSavedInfo) _then;

/// Create a copy of ImmichSavedInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? serverUrl = null,Object? apiKey = null,Object? email = null,}) {
  return _then(_ImmichSavedInfo(
serverUrl: null == serverUrl ? _self.serverUrl : serverUrl // ignore: cast_nullable_to_non_nullable
as String,apiKey: null == apiKey ? _self.apiKey : apiKey // ignore: cast_nullable_to_non_nullable
as String,email: null == email ? _self.email : email // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$ImportFileInfo {

 String get name; String get state; double? get fraction; String? get error;
/// Create a copy of ImportFileInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImportFileInfoCopyWith<ImportFileInfo> get copyWith => _$ImportFileInfoCopyWithImpl<ImportFileInfo>(this as ImportFileInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImportFileInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImportFileInfo&&(identical(other.name, _this.name) || other.name == _this.name)&&(identical(other.state, _this.state) || other.state == _this.state)&&(identical(other.fraction, _this.fraction) || other.fraction == _this.fraction)&&(identical(other.error, _this.error) || other.error == _this.error));
}


@override
int get hashCode {
  final _this = this as ImportFileInfo;
  return Object.hash(runtimeType,_this.name,_this.state,_this.fraction,_this.error);
}

@override
String toString() {
  final _this = this as ImportFileInfo;
  return 'ImportFileInfo(name: ${_this.name}, state: ${_this.state}, fraction: ${_this.fraction}, error: ${_this.error})';
}


}

/// @nodoc
abstract mixin class $ImportFileInfoCopyWith<$Res>  {
  factory $ImportFileInfoCopyWith(ImportFileInfo value, $Res Function(ImportFileInfo) _then) = _$ImportFileInfoCopyWithImpl;
@useResult
$Res call({
 String name, String state, double? fraction, String? error
});




}
/// @nodoc
class _$ImportFileInfoCopyWithImpl<$Res>
    implements $ImportFileInfoCopyWith<$Res> {
  _$ImportFileInfoCopyWithImpl(this._self, this._then);

  final ImportFileInfo _self;
  final $Res Function(ImportFileInfo) _then;

/// Create a copy of ImportFileInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? name = null,Object? state = null,Object? fraction = freezed,Object? error = freezed,}) {
  return _then(ImportFileInfo(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as String,fraction: freezed == fraction ? _self.fraction : fraction // ignore: cast_nullable_to_non_nullable
as double?,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [ImportFileInfo].
extension ImportFileInfoPatterns on ImportFileInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImportFileInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImportFileInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImportFileInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImportFileInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImportFileInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImportFileInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String name,  String state,  double? fraction,  String? error)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImportFileInfo() when $default != null:
return $default(_that.name,_that.state,_that.fraction,_that.error);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String name,  String state,  double? fraction,  String? error)  $default,) {final _that = this;
switch (_that) {
case _ImportFileInfo():
return $default(_that.name,_that.state,_that.fraction,_that.error);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String name,  String state,  double? fraction,  String? error)?  $default,) {final _that = this;
switch (_that) {
case _ImportFileInfo() when $default != null:
return $default(_that.name,_that.state,_that.fraction,_that.error);case _:
  return null;

}
}

}

/// @nodoc


class _ImportFileInfo implements ImportFileInfo {
  const _ImportFileInfo({required this.name, required this.state, this.fraction, this.error});
  

@override final  String name;
@override final  String state;
@override final  double? fraction;
@override final  String? error;

/// Create a copy of ImportFileInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImportFileInfoCopyWith<_ImportFileInfo> get copyWith => __$ImportFileInfoCopyWithImpl<_ImportFileInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImportFileInfo&&(identical(other.name, name) || other.name == name)&&(identical(other.state, state) || other.state == state)&&(identical(other.fraction, fraction) || other.fraction == fraction)&&(identical(other.error, error) || other.error == error));
}


@override
int get hashCode {
    return Object.hash(runtimeType,name,state,fraction,error);
}

@override
String toString() {
    return 'ImportFileInfo(name: $name, state: $state, fraction: $fraction, error: $error)';
}


}

/// @nodoc
abstract mixin class _$ImportFileInfoCopyWith<$Res> implements $ImportFileInfoCopyWith<$Res> {
  factory _$ImportFileInfoCopyWith(_ImportFileInfo value, $Res Function(_ImportFileInfo) _then) = __$ImportFileInfoCopyWithImpl;
@override @useResult
$Res call({
 String name, String state, double? fraction, String? error
});




}
/// @nodoc
class __$ImportFileInfoCopyWithImpl<$Res>
    implements _$ImportFileInfoCopyWith<$Res> {
  __$ImportFileInfoCopyWithImpl(this._self, this._then);

  final _ImportFileInfo _self;
  final $Res Function(_ImportFileInfo) _then;

/// Create a copy of ImportFileInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? name = null,Object? state = null,Object? fraction = freezed,Object? error = freezed,}) {
  return _then(_ImportFileInfo(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as String,fraction: freezed == fraction ? _self.fraction : fraction // ignore: cast_nullable_to_non_nullable
as double?,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$ImportOutcomeInfo {

 PlatformInt64 get added; PlatformInt64 get alreadyThere; PlatformInt64 get notPhotos; List<String> get failed; List<String> get conflicts; bool get importStarted;
/// Create a copy of ImportOutcomeInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImportOutcomeInfoCopyWith<ImportOutcomeInfo> get copyWith => _$ImportOutcomeInfoCopyWithImpl<ImportOutcomeInfo>(this as ImportOutcomeInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImportOutcomeInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImportOutcomeInfo&&(identical(other.added, _this.added) || other.added == _this.added)&&(identical(other.alreadyThere, _this.alreadyThere) || other.alreadyThere == _this.alreadyThere)&&(identical(other.notPhotos, _this.notPhotos) || other.notPhotos == _this.notPhotos)&&const DeepCollectionEquality().equals(other.failed, _this.failed)&&const DeepCollectionEquality().equals(other.conflicts, _this.conflicts)&&(identical(other.importStarted, _this.importStarted) || other.importStarted == _this.importStarted));
}


@override
int get hashCode {
  final _this = this as ImportOutcomeInfo;
  return Object.hash(runtimeType,_this.added,_this.alreadyThere,_this.notPhotos,const DeepCollectionEquality().hash(_this.failed),const DeepCollectionEquality().hash(_this.conflicts),_this.importStarted);
}

@override
String toString() {
  final _this = this as ImportOutcomeInfo;
  return 'ImportOutcomeInfo(added: ${_this.added}, alreadyThere: ${_this.alreadyThere}, notPhotos: ${_this.notPhotos}, failed: ${_this.failed}, conflicts: ${_this.conflicts}, importStarted: ${_this.importStarted})';
}


}

/// @nodoc
abstract mixin class $ImportOutcomeInfoCopyWith<$Res>  {
  factory $ImportOutcomeInfoCopyWith(ImportOutcomeInfo value, $Res Function(ImportOutcomeInfo) _then) = _$ImportOutcomeInfoCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 added, PlatformInt64 alreadyThere, PlatformInt64 notPhotos, List<String> failed, List<String> conflicts, bool importStarted
});




}
/// @nodoc
class _$ImportOutcomeInfoCopyWithImpl<$Res>
    implements $ImportOutcomeInfoCopyWith<$Res> {
  _$ImportOutcomeInfoCopyWithImpl(this._self, this._then);

  final ImportOutcomeInfo _self;
  final $Res Function(ImportOutcomeInfo) _then;

/// Create a copy of ImportOutcomeInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? added = null,Object? alreadyThere = null,Object? notPhotos = null,Object? failed = null,Object? conflicts = null,Object? importStarted = null,}) {
  return _then(ImportOutcomeInfo(
added: null == added ? _self.added : added // ignore: cast_nullable_to_non_nullable
as PlatformInt64,alreadyThere: null == alreadyThere ? _self.alreadyThere : alreadyThere // ignore: cast_nullable_to_non_nullable
as PlatformInt64,notPhotos: null == notPhotos ? _self.notPhotos : notPhotos // ignore: cast_nullable_to_non_nullable
as PlatformInt64,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as List<String>,conflicts: null == conflicts ? _self.conflicts : conflicts // ignore: cast_nullable_to_non_nullable
as List<String>,importStarted: null == importStarted ? _self.importStarted : importStarted // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [ImportOutcomeInfo].
extension ImportOutcomeInfoPatterns on ImportOutcomeInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImportOutcomeInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImportOutcomeInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImportOutcomeInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImportOutcomeInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImportOutcomeInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImportOutcomeInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 added,  PlatformInt64 alreadyThere,  PlatformInt64 notPhotos,  List<String> failed,  List<String> conflicts,  bool importStarted)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImportOutcomeInfo() when $default != null:
return $default(_that.added,_that.alreadyThere,_that.notPhotos,_that.failed,_that.conflicts,_that.importStarted);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 added,  PlatformInt64 alreadyThere,  PlatformInt64 notPhotos,  List<String> failed,  List<String> conflicts,  bool importStarted)  $default,) {final _that = this;
switch (_that) {
case _ImportOutcomeInfo():
return $default(_that.added,_that.alreadyThere,_that.notPhotos,_that.failed,_that.conflicts,_that.importStarted);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 added,  PlatformInt64 alreadyThere,  PlatformInt64 notPhotos,  List<String> failed,  List<String> conflicts,  bool importStarted)?  $default,) {final _that = this;
switch (_that) {
case _ImportOutcomeInfo() when $default != null:
return $default(_that.added,_that.alreadyThere,_that.notPhotos,_that.failed,_that.conflicts,_that.importStarted);case _:
  return null;

}
}

}

/// @nodoc


class _ImportOutcomeInfo implements ImportOutcomeInfo {
  const _ImportOutcomeInfo({required this.added, required this.alreadyThere, required this.notPhotos, required  List<String> failed, required  List<String> conflicts, required this.importStarted}): _failed = failed,_conflicts = conflicts;
  

@override final  PlatformInt64 added;
@override final  PlatformInt64 alreadyThere;
@override final  PlatformInt64 notPhotos;
 final  List<String> _failed;
@override List<String> get failed {
  if (_failed is EqualUnmodifiableListView) return _failed;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_failed);
}

 final  List<String> _conflicts;
@override List<String> get conflicts {
  if (_conflicts is EqualUnmodifiableListView) return _conflicts;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_conflicts);
}

@override final  bool importStarted;

/// Create a copy of ImportOutcomeInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImportOutcomeInfoCopyWith<_ImportOutcomeInfo> get copyWith => __$ImportOutcomeInfoCopyWithImpl<_ImportOutcomeInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImportOutcomeInfo&&(identical(other.added, added) || other.added == added)&&(identical(other.alreadyThere, alreadyThere) || other.alreadyThere == alreadyThere)&&(identical(other.notPhotos, notPhotos) || other.notPhotos == notPhotos)&&const DeepCollectionEquality().equals(other.failed, _failed)&&const DeepCollectionEquality().equals(other.conflicts, _conflicts)&&(identical(other.importStarted, importStarted) || other.importStarted == importStarted));
}


@override
int get hashCode {
    return Object.hash(runtimeType,added,alreadyThere,notPhotos,const DeepCollectionEquality().hash(_failed),const DeepCollectionEquality().hash(_conflicts),importStarted);
}

@override
String toString() {
    return 'ImportOutcomeInfo(added: $added, alreadyThere: $alreadyThere, notPhotos: $notPhotos, failed: $failed, conflicts: $conflicts, importStarted: $importStarted)';
}


}

/// @nodoc
abstract mixin class _$ImportOutcomeInfoCopyWith<$Res> implements $ImportOutcomeInfoCopyWith<$Res> {
  factory _$ImportOutcomeInfoCopyWith(_ImportOutcomeInfo value, $Res Function(_ImportOutcomeInfo) _then) = __$ImportOutcomeInfoCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 added, PlatformInt64 alreadyThere, PlatformInt64 notPhotos, List<String> failed, List<String> conflicts, bool importStarted
});




}
/// @nodoc
class __$ImportOutcomeInfoCopyWithImpl<$Res>
    implements _$ImportOutcomeInfoCopyWith<$Res> {
  __$ImportOutcomeInfoCopyWithImpl(this._self, this._then);

  final _ImportOutcomeInfo _self;
  final $Res Function(_ImportOutcomeInfo) _then;

/// Create a copy of ImportOutcomeInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? added = null,Object? alreadyThere = null,Object? notPhotos = null,Object? failed = null,Object? conflicts = null,Object? importStarted = null,}) {
  return _then(_ImportOutcomeInfo(
added: null == added ? _self.added : added // ignore: cast_nullable_to_non_nullable
as PlatformInt64,alreadyThere: null == alreadyThere ? _self.alreadyThere : alreadyThere // ignore: cast_nullable_to_non_nullable
as PlatformInt64,notPhotos: null == notPhotos ? _self.notPhotos : notPhotos // ignore: cast_nullable_to_non_nullable
as PlatformInt64,failed: null == failed ? _self._failed : failed // ignore: cast_nullable_to_non_nullable
as List<String>,conflicts: null == conflicts ? _self._conflicts : conflicts // ignore: cast_nullable_to_non_nullable
as List<String>,importStarted: null == importStarted ? _self.importStarted : importStarted // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$ImportRecordInfo {

 String get id; String get owner; String get source; String get title; String get detail; PlatformInt64 get endedMs; String get outcome; PlatformInt64 get imported; PlatformInt64 get alreadyThere; PlatformInt64 get failed; PlatformInt64 get bytes; String? get error; bool get canRetry;
/// Create a copy of ImportRecordInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImportRecordInfoCopyWith<ImportRecordInfo> get copyWith => _$ImportRecordInfoCopyWithImpl<ImportRecordInfo>(this as ImportRecordInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImportRecordInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImportRecordInfo&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.owner, _this.owner) || other.owner == _this.owner)&&(identical(other.source, _this.source) || other.source == _this.source)&&(identical(other.title, _this.title) || other.title == _this.title)&&(identical(other.detail, _this.detail) || other.detail == _this.detail)&&(identical(other.endedMs, _this.endedMs) || other.endedMs == _this.endedMs)&&(identical(other.outcome, _this.outcome) || other.outcome == _this.outcome)&&(identical(other.imported, _this.imported) || other.imported == _this.imported)&&(identical(other.alreadyThere, _this.alreadyThere) || other.alreadyThere == _this.alreadyThere)&&(identical(other.failed, _this.failed) || other.failed == _this.failed)&&(identical(other.bytes, _this.bytes) || other.bytes == _this.bytes)&&(identical(other.error, _this.error) || other.error == _this.error)&&(identical(other.canRetry, _this.canRetry) || other.canRetry == _this.canRetry));
}


@override
int get hashCode {
  final _this = this as ImportRecordInfo;
  return Object.hash(runtimeType,_this.id,_this.owner,_this.source,_this.title,_this.detail,_this.endedMs,_this.outcome,_this.imported,_this.alreadyThere,_this.failed,_this.bytes,_this.error,_this.canRetry);
}

@override
String toString() {
  final _this = this as ImportRecordInfo;
  return 'ImportRecordInfo(id: ${_this.id}, owner: ${_this.owner}, source: ${_this.source}, title: ${_this.title}, detail: ${_this.detail}, endedMs: ${_this.endedMs}, outcome: ${_this.outcome}, imported: ${_this.imported}, alreadyThere: ${_this.alreadyThere}, failed: ${_this.failed}, bytes: ${_this.bytes}, error: ${_this.error}, canRetry: ${_this.canRetry})';
}


}

/// @nodoc
abstract mixin class $ImportRecordInfoCopyWith<$Res>  {
  factory $ImportRecordInfoCopyWith(ImportRecordInfo value, $Res Function(ImportRecordInfo) _then) = _$ImportRecordInfoCopyWithImpl;
@useResult
$Res call({
 String id, String owner, String source, String title, String detail, PlatformInt64 endedMs, String outcome, PlatformInt64 imported, PlatformInt64 alreadyThere, PlatformInt64 failed, PlatformInt64 bytes, String? error, bool canRetry
});




}
/// @nodoc
class _$ImportRecordInfoCopyWithImpl<$Res>
    implements $ImportRecordInfoCopyWith<$Res> {
  _$ImportRecordInfoCopyWithImpl(this._self, this._then);

  final ImportRecordInfo _self;
  final $Res Function(ImportRecordInfo) _then;

/// Create a copy of ImportRecordInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? id = null,Object? owner = null,Object? source = null,Object? title = null,Object? detail = null,Object? endedMs = null,Object? outcome = null,Object? imported = null,Object? alreadyThere = null,Object? failed = null,Object? bytes = null,Object? error = freezed,Object? canRetry = null,}) {
  return _then(ImportRecordInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,owner: null == owner ? _self.owner : owner // ignore: cast_nullable_to_non_nullable
as String,source: null == source ? _self.source : source // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,detail: null == detail ? _self.detail : detail // ignore: cast_nullable_to_non_nullable
as String,endedMs: null == endedMs ? _self.endedMs : endedMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64,outcome: null == outcome ? _self.outcome : outcome // ignore: cast_nullable_to_non_nullable
as String,imported: null == imported ? _self.imported : imported // ignore: cast_nullable_to_non_nullable
as PlatformInt64,alreadyThere: null == alreadyThere ? _self.alreadyThere : alreadyThere // ignore: cast_nullable_to_non_nullable
as PlatformInt64,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,canRetry: null == canRetry ? _self.canRetry : canRetry // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [ImportRecordInfo].
extension ImportRecordInfoPatterns on ImportRecordInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImportRecordInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImportRecordInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImportRecordInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImportRecordInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImportRecordInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImportRecordInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String id,  String owner,  String source,  String title,  String detail,  PlatformInt64 endedMs,  String outcome,  PlatformInt64 imported,  PlatformInt64 alreadyThere,  PlatformInt64 failed,  PlatformInt64 bytes,  String? error,  bool canRetry)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImportRecordInfo() when $default != null:
return $default(_that.id,_that.owner,_that.source,_that.title,_that.detail,_that.endedMs,_that.outcome,_that.imported,_that.alreadyThere,_that.failed,_that.bytes,_that.error,_that.canRetry);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String id,  String owner,  String source,  String title,  String detail,  PlatformInt64 endedMs,  String outcome,  PlatformInt64 imported,  PlatformInt64 alreadyThere,  PlatformInt64 failed,  PlatformInt64 bytes,  String? error,  bool canRetry)  $default,) {final _that = this;
switch (_that) {
case _ImportRecordInfo():
return $default(_that.id,_that.owner,_that.source,_that.title,_that.detail,_that.endedMs,_that.outcome,_that.imported,_that.alreadyThere,_that.failed,_that.bytes,_that.error,_that.canRetry);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String id,  String owner,  String source,  String title,  String detail,  PlatformInt64 endedMs,  String outcome,  PlatformInt64 imported,  PlatformInt64 alreadyThere,  PlatformInt64 failed,  PlatformInt64 bytes,  String? error,  bool canRetry)?  $default,) {final _that = this;
switch (_that) {
case _ImportRecordInfo() when $default != null:
return $default(_that.id,_that.owner,_that.source,_that.title,_that.detail,_that.endedMs,_that.outcome,_that.imported,_that.alreadyThere,_that.failed,_that.bytes,_that.error,_that.canRetry);case _:
  return null;

}
}

}

/// @nodoc


class _ImportRecordInfo implements ImportRecordInfo {
  const _ImportRecordInfo({required this.id, required this.owner, required this.source, required this.title, required this.detail, required this.endedMs, required this.outcome, required this.imported, required this.alreadyThere, required this.failed, required this.bytes, this.error, required this.canRetry});
  

@override final  String id;
@override final  String owner;
@override final  String source;
@override final  String title;
@override final  String detail;
@override final  PlatformInt64 endedMs;
@override final  String outcome;
@override final  PlatformInt64 imported;
@override final  PlatformInt64 alreadyThere;
@override final  PlatformInt64 failed;
@override final  PlatformInt64 bytes;
@override final  String? error;
@override final  bool canRetry;

/// Create a copy of ImportRecordInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImportRecordInfoCopyWith<_ImportRecordInfo> get copyWith => __$ImportRecordInfoCopyWithImpl<_ImportRecordInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImportRecordInfo&&(identical(other.id, id) || other.id == id)&&(identical(other.owner, owner) || other.owner == owner)&&(identical(other.source, source) || other.source == source)&&(identical(other.title, title) || other.title == title)&&(identical(other.detail, detail) || other.detail == detail)&&(identical(other.endedMs, endedMs) || other.endedMs == endedMs)&&(identical(other.outcome, outcome) || other.outcome == outcome)&&(identical(other.imported, imported) || other.imported == imported)&&(identical(other.alreadyThere, alreadyThere) || other.alreadyThere == alreadyThere)&&(identical(other.failed, failed) || other.failed == failed)&&(identical(other.bytes, bytes) || other.bytes == bytes)&&(identical(other.error, error) || other.error == error)&&(identical(other.canRetry, canRetry) || other.canRetry == canRetry));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,owner,source,title,detail,endedMs,outcome,imported,alreadyThere,failed,bytes,error,canRetry);
}

@override
String toString() {
    return 'ImportRecordInfo(id: $id, owner: $owner, source: $source, title: $title, detail: $detail, endedMs: $endedMs, outcome: $outcome, imported: $imported, alreadyThere: $alreadyThere, failed: $failed, bytes: $bytes, error: $error, canRetry: $canRetry)';
}


}

/// @nodoc
abstract mixin class _$ImportRecordInfoCopyWith<$Res> implements $ImportRecordInfoCopyWith<$Res> {
  factory _$ImportRecordInfoCopyWith(_ImportRecordInfo value, $Res Function(_ImportRecordInfo) _then) = __$ImportRecordInfoCopyWithImpl;
@override @useResult
$Res call({
 String id, String owner, String source, String title, String detail, PlatformInt64 endedMs, String outcome, PlatformInt64 imported, PlatformInt64 alreadyThere, PlatformInt64 failed, PlatformInt64 bytes, String? error, bool canRetry
});




}
/// @nodoc
class __$ImportRecordInfoCopyWithImpl<$Res>
    implements _$ImportRecordInfoCopyWith<$Res> {
  __$ImportRecordInfoCopyWithImpl(this._self, this._then);

  final _ImportRecordInfo _self;
  final $Res Function(_ImportRecordInfo) _then;

/// Create a copy of ImportRecordInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? owner = null,Object? source = null,Object? title = null,Object? detail = null,Object? endedMs = null,Object? outcome = null,Object? imported = null,Object? alreadyThere = null,Object? failed = null,Object? bytes = null,Object? error = freezed,Object? canRetry = null,}) {
  return _then(_ImportRecordInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,owner: null == owner ? _self.owner : owner // ignore: cast_nullable_to_non_nullable
as String,source: null == source ? _self.source : source // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,detail: null == detail ? _self.detail : detail // ignore: cast_nullable_to_non_nullable
as String,endedMs: null == endedMs ? _self.endedMs : endedMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64,outcome: null == outcome ? _self.outcome : outcome // ignore: cast_nullable_to_non_nullable
as String,imported: null == imported ? _self.imported : imported // ignore: cast_nullable_to_non_nullable
as PlatformInt64,alreadyThere: null == alreadyThere ? _self.alreadyThere : alreadyThere // ignore: cast_nullable_to_non_nullable
as PlatformInt64,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,canRetry: null == canRetry ? _self.canRetry : canRetry // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$ImportSourceInfo {

 String get owner; String get label; bool get startable;
/// Create a copy of ImportSourceInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImportSourceInfoCopyWith<ImportSourceInfo> get copyWith => _$ImportSourceInfoCopyWithImpl<ImportSourceInfo>(this as ImportSourceInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImportSourceInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImportSourceInfo&&(identical(other.owner, _this.owner) || other.owner == _this.owner)&&(identical(other.label, _this.label) || other.label == _this.label)&&(identical(other.startable, _this.startable) || other.startable == _this.startable));
}


@override
int get hashCode {
  final _this = this as ImportSourceInfo;
  return Object.hash(runtimeType,_this.owner,_this.label,_this.startable);
}

@override
String toString() {
  final _this = this as ImportSourceInfo;
  return 'ImportSourceInfo(owner: ${_this.owner}, label: ${_this.label}, startable: ${_this.startable})';
}


}

/// @nodoc
abstract mixin class $ImportSourceInfoCopyWith<$Res>  {
  factory $ImportSourceInfoCopyWith(ImportSourceInfo value, $Res Function(ImportSourceInfo) _then) = _$ImportSourceInfoCopyWithImpl;
@useResult
$Res call({
 String owner, String label, bool startable
});




}
/// @nodoc
class _$ImportSourceInfoCopyWithImpl<$Res>
    implements $ImportSourceInfoCopyWith<$Res> {
  _$ImportSourceInfoCopyWithImpl(this._self, this._then);

  final ImportSourceInfo _self;
  final $Res Function(ImportSourceInfo) _then;

/// Create a copy of ImportSourceInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? owner = null,Object? label = null,Object? startable = null,}) {
  return _then(ImportSourceInfo(
owner: null == owner ? _self.owner : owner // ignore: cast_nullable_to_non_nullable
as String,label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,startable: null == startable ? _self.startable : startable // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [ImportSourceInfo].
extension ImportSourceInfoPatterns on ImportSourceInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImportSourceInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImportSourceInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImportSourceInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImportSourceInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImportSourceInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImportSourceInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String owner,  String label,  bool startable)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImportSourceInfo() when $default != null:
return $default(_that.owner,_that.label,_that.startable);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String owner,  String label,  bool startable)  $default,) {final _that = this;
switch (_that) {
case _ImportSourceInfo():
return $default(_that.owner,_that.label,_that.startable);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String owner,  String label,  bool startable)?  $default,) {final _that = this;
switch (_that) {
case _ImportSourceInfo() when $default != null:
return $default(_that.owner,_that.label,_that.startable);case _:
  return null;

}
}

}

/// @nodoc


class _ImportSourceInfo implements ImportSourceInfo {
  const _ImportSourceInfo({required this.owner, required this.label, required this.startable});
  

@override final  String owner;
@override final  String label;
@override final  bool startable;

/// Create a copy of ImportSourceInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImportSourceInfoCopyWith<_ImportSourceInfo> get copyWith => __$ImportSourceInfoCopyWithImpl<_ImportSourceInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImportSourceInfo&&(identical(other.owner, owner) || other.owner == owner)&&(identical(other.label, label) || other.label == label)&&(identical(other.startable, startable) || other.startable == startable));
}


@override
int get hashCode {
    return Object.hash(runtimeType,owner,label,startable);
}

@override
String toString() {
    return 'ImportSourceInfo(owner: $owner, label: $label, startable: $startable)';
}


}

/// @nodoc
abstract mixin class _$ImportSourceInfoCopyWith<$Res> implements $ImportSourceInfoCopyWith<$Res> {
  factory _$ImportSourceInfoCopyWith(_ImportSourceInfo value, $Res Function(_ImportSourceInfo) _then) = __$ImportSourceInfoCopyWithImpl;
@override @useResult
$Res call({
 String owner, String label, bool startable
});




}
/// @nodoc
class __$ImportSourceInfoCopyWithImpl<$Res>
    implements _$ImportSourceInfoCopyWith<$Res> {
  __$ImportSourceInfoCopyWithImpl(this._self, this._then);

  final _ImportSourceInfo _self;
  final $Res Function(_ImportSourceInfo) _then;

/// Create a copy of ImportSourceInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? owner = null,Object? label = null,Object? startable = null,}) {
  return _then(_ImportSourceInfo(
owner: null == owner ? _self.owner : owner // ignore: cast_nullable_to_non_nullable
as String,label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,startable: null == startable ? _self.startable : startable // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$ImportStatInfo {

 String get label; String get value;
/// Create a copy of ImportStatInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImportStatInfoCopyWith<ImportStatInfo> get copyWith => _$ImportStatInfoCopyWithImpl<ImportStatInfo>(this as ImportStatInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImportStatInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImportStatInfo&&(identical(other.label, _this.label) || other.label == _this.label)&&(identical(other.value, _this.value) || other.value == _this.value));
}


@override
int get hashCode {
  final _this = this as ImportStatInfo;
  return Object.hash(runtimeType,_this.label,_this.value);
}

@override
String toString() {
  final _this = this as ImportStatInfo;
  return 'ImportStatInfo(label: ${_this.label}, value: ${_this.value})';
}


}

/// @nodoc
abstract mixin class $ImportStatInfoCopyWith<$Res>  {
  factory $ImportStatInfoCopyWith(ImportStatInfo value, $Res Function(ImportStatInfo) _then) = _$ImportStatInfoCopyWithImpl;
@useResult
$Res call({
 String label, String value
});




}
/// @nodoc
class _$ImportStatInfoCopyWithImpl<$Res>
    implements $ImportStatInfoCopyWith<$Res> {
  _$ImportStatInfoCopyWithImpl(this._self, this._then);

  final ImportStatInfo _self;
  final $Res Function(ImportStatInfo) _then;

/// Create a copy of ImportStatInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? label = null,Object? value = null,}) {
  return _then(ImportStatInfo(
label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,value: null == value ? _self.value : value // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [ImportStatInfo].
extension ImportStatInfoPatterns on ImportStatInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImportStatInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImportStatInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImportStatInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImportStatInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImportStatInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImportStatInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String label,  String value)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImportStatInfo() when $default != null:
return $default(_that.label,_that.value);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String label,  String value)  $default,) {final _that = this;
switch (_that) {
case _ImportStatInfo():
return $default(_that.label,_that.value);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String label,  String value)?  $default,) {final _that = this;
switch (_that) {
case _ImportStatInfo() when $default != null:
return $default(_that.label,_that.value);case _:
  return null;

}
}

}

/// @nodoc


class _ImportStatInfo implements ImportStatInfo {
  const _ImportStatInfo({required this.label, required this.value});
  

@override final  String label;
@override final  String value;

/// Create a copy of ImportStatInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImportStatInfoCopyWith<_ImportStatInfo> get copyWith => __$ImportStatInfoCopyWithImpl<_ImportStatInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImportStatInfo&&(identical(other.label, label) || other.label == label)&&(identical(other.value, value) || other.value == value));
}


@override
int get hashCode {
    return Object.hash(runtimeType,label,value);
}

@override
String toString() {
    return 'ImportStatInfo(label: $label, value: $value)';
}


}

/// @nodoc
abstract mixin class _$ImportStatInfoCopyWith<$Res> implements $ImportStatInfoCopyWith<$Res> {
  factory _$ImportStatInfoCopyWith(_ImportStatInfo value, $Res Function(_ImportStatInfo) _then) = __$ImportStatInfoCopyWithImpl;
@override @useResult
$Res call({
 String label, String value
});




}
/// @nodoc
class __$ImportStatInfoCopyWithImpl<$Res>
    implements _$ImportStatInfoCopyWith<$Res> {
  __$ImportStatInfoCopyWithImpl(this._self, this._then);

  final _ImportStatInfo _self;
  final $Res Function(_ImportStatInfo) _then;

/// Create a copy of ImportStatInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? label = null,Object? value = null,}) {
  return _then(_ImportStatInfo(
label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,value: null == value ? _self.value : value // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$ImportStateInfo {

 String get owner; String get source; String get title; String get stage; bool get stopping; bool get discovering; bool get measurable; PlatformInt64 get filesDone; PlatformInt64 get filesTotal; PlatformInt64 get bytesDone; PlatformInt64 get bytesTotal; PlatformInt64 get imported; PlatformInt64 get alreadyThere; PlatformInt64 get failed; PlatformInt64 get sent; String? get note; double get fraction; int get workers; int get maxWorkers; String? get error; bool get stopped; String get outcome; List<String> get problems; List<ImportFileInfo> get files; ImportRecordInfo? get lastRecord; List<ImportStatInfo> get extra;
/// Create a copy of ImportStateInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ImportStateInfoCopyWith<ImportStateInfo> get copyWith => _$ImportStateInfoCopyWithImpl<ImportStateInfo>(this as ImportStateInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ImportStateInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ImportStateInfo&&(identical(other.owner, _this.owner) || other.owner == _this.owner)&&(identical(other.source, _this.source) || other.source == _this.source)&&(identical(other.title, _this.title) || other.title == _this.title)&&(identical(other.stage, _this.stage) || other.stage == _this.stage)&&(identical(other.stopping, _this.stopping) || other.stopping == _this.stopping)&&(identical(other.discovering, _this.discovering) || other.discovering == _this.discovering)&&(identical(other.measurable, _this.measurable) || other.measurable == _this.measurable)&&(identical(other.filesDone, _this.filesDone) || other.filesDone == _this.filesDone)&&(identical(other.filesTotal, _this.filesTotal) || other.filesTotal == _this.filesTotal)&&(identical(other.bytesDone, _this.bytesDone) || other.bytesDone == _this.bytesDone)&&(identical(other.bytesTotal, _this.bytesTotal) || other.bytesTotal == _this.bytesTotal)&&(identical(other.imported, _this.imported) || other.imported == _this.imported)&&(identical(other.alreadyThere, _this.alreadyThere) || other.alreadyThere == _this.alreadyThere)&&(identical(other.failed, _this.failed) || other.failed == _this.failed)&&(identical(other.sent, _this.sent) || other.sent == _this.sent)&&(identical(other.note, _this.note) || other.note == _this.note)&&(identical(other.fraction, _this.fraction) || other.fraction == _this.fraction)&&(identical(other.workers, _this.workers) || other.workers == _this.workers)&&(identical(other.maxWorkers, _this.maxWorkers) || other.maxWorkers == _this.maxWorkers)&&(identical(other.error, _this.error) || other.error == _this.error)&&(identical(other.stopped, _this.stopped) || other.stopped == _this.stopped)&&(identical(other.outcome, _this.outcome) || other.outcome == _this.outcome)&&const DeepCollectionEquality().equals(other.problems, _this.problems)&&const DeepCollectionEquality().equals(other.files, _this.files)&&(identical(other.lastRecord, _this.lastRecord) || other.lastRecord == _this.lastRecord)&&const DeepCollectionEquality().equals(other.extra, _this.extra));
}


@override
int get hashCode {
  final _this = this as ImportStateInfo;
  return Object.hashAll([runtimeType,_this.owner,_this.source,_this.title,_this.stage,_this.stopping,_this.discovering,_this.measurable,_this.filesDone,_this.filesTotal,_this.bytesDone,_this.bytesTotal,_this.imported,_this.alreadyThere,_this.failed,_this.sent,_this.note,_this.fraction,_this.workers,_this.maxWorkers,_this.error,_this.stopped,_this.outcome,const DeepCollectionEquality().hash(_this.problems),const DeepCollectionEquality().hash(_this.files),_this.lastRecord,const DeepCollectionEquality().hash(_this.extra)]);
}

@override
String toString() {
  final _this = this as ImportStateInfo;
  return 'ImportStateInfo(owner: ${_this.owner}, source: ${_this.source}, title: ${_this.title}, stage: ${_this.stage}, stopping: ${_this.stopping}, discovering: ${_this.discovering}, measurable: ${_this.measurable}, filesDone: ${_this.filesDone}, filesTotal: ${_this.filesTotal}, bytesDone: ${_this.bytesDone}, bytesTotal: ${_this.bytesTotal}, imported: ${_this.imported}, alreadyThere: ${_this.alreadyThere}, failed: ${_this.failed}, sent: ${_this.sent}, note: ${_this.note}, fraction: ${_this.fraction}, workers: ${_this.workers}, maxWorkers: ${_this.maxWorkers}, error: ${_this.error}, stopped: ${_this.stopped}, outcome: ${_this.outcome}, problems: ${_this.problems}, files: ${_this.files}, lastRecord: ${_this.lastRecord}, extra: ${_this.extra})';
}


}

/// @nodoc
abstract mixin class $ImportStateInfoCopyWith<$Res>  {
  factory $ImportStateInfoCopyWith(ImportStateInfo value, $Res Function(ImportStateInfo) _then) = _$ImportStateInfoCopyWithImpl;
@useResult
$Res call({
 String owner, String source, String title, String stage, bool stopping, bool discovering, bool measurable, PlatformInt64 filesDone, PlatformInt64 filesTotal, PlatformInt64 bytesDone, PlatformInt64 bytesTotal, PlatformInt64 imported, PlatformInt64 alreadyThere, PlatformInt64 failed, PlatformInt64 sent, String? note, double fraction, int workers, int maxWorkers, String? error, bool stopped, String outcome, List<String> problems, List<ImportFileInfo> files, ImportRecordInfo? lastRecord, List<ImportStatInfo> extra
});


$ImportRecordInfoCopyWith<$Res>? get lastRecord;

}
/// @nodoc
class _$ImportStateInfoCopyWithImpl<$Res>
    implements $ImportStateInfoCopyWith<$Res> {
  _$ImportStateInfoCopyWithImpl(this._self, this._then);

  final ImportStateInfo _self;
  final $Res Function(ImportStateInfo) _then;

/// Create a copy of ImportStateInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? owner = null,Object? source = null,Object? title = null,Object? stage = null,Object? stopping = null,Object? discovering = null,Object? measurable = null,Object? filesDone = null,Object? filesTotal = null,Object? bytesDone = null,Object? bytesTotal = null,Object? imported = null,Object? alreadyThere = null,Object? failed = null,Object? sent = null,Object? note = freezed,Object? fraction = null,Object? workers = null,Object? maxWorkers = null,Object? error = freezed,Object? stopped = null,Object? outcome = null,Object? problems = null,Object? files = null,Object? lastRecord = freezed,Object? extra = null,}) {
  return _then(ImportStateInfo(
owner: null == owner ? _self.owner : owner // ignore: cast_nullable_to_non_nullable
as String,source: null == source ? _self.source : source // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,stage: null == stage ? _self.stage : stage // ignore: cast_nullable_to_non_nullable
as String,stopping: null == stopping ? _self.stopping : stopping // ignore: cast_nullable_to_non_nullable
as bool,discovering: null == discovering ? _self.discovering : discovering // ignore: cast_nullable_to_non_nullable
as bool,measurable: null == measurable ? _self.measurable : measurable // ignore: cast_nullable_to_non_nullable
as bool,filesDone: null == filesDone ? _self.filesDone : filesDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64,filesTotal: null == filesTotal ? _self.filesTotal : filesTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytesDone: null == bytesDone ? _self.bytesDone : bytesDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytesTotal: null == bytesTotal ? _self.bytesTotal : bytesTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64,imported: null == imported ? _self.imported : imported // ignore: cast_nullable_to_non_nullable
as PlatformInt64,alreadyThere: null == alreadyThere ? _self.alreadyThere : alreadyThere // ignore: cast_nullable_to_non_nullable
as PlatformInt64,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,sent: null == sent ? _self.sent : sent // ignore: cast_nullable_to_non_nullable
as PlatformInt64,note: freezed == note ? _self.note : note // ignore: cast_nullable_to_non_nullable
as String?,fraction: null == fraction ? _self.fraction : fraction // ignore: cast_nullable_to_non_nullable
as double,workers: null == workers ? _self.workers : workers // ignore: cast_nullable_to_non_nullable
as int,maxWorkers: null == maxWorkers ? _self.maxWorkers : maxWorkers // ignore: cast_nullable_to_non_nullable
as int,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,stopped: null == stopped ? _self.stopped : stopped // ignore: cast_nullable_to_non_nullable
as bool,outcome: null == outcome ? _self.outcome : outcome // ignore: cast_nullable_to_non_nullable
as String,problems: null == problems ? _self.problems : problems // ignore: cast_nullable_to_non_nullable
as List<String>,files: null == files ? _self.files : files // ignore: cast_nullable_to_non_nullable
as List<ImportFileInfo>,lastRecord: freezed == lastRecord ? _self.lastRecord : lastRecord // ignore: cast_nullable_to_non_nullable
as ImportRecordInfo?,extra: null == extra ? _self.extra : extra // ignore: cast_nullable_to_non_nullable
as List<ImportStatInfo>,
  ));
}
/// Create a copy of ImportStateInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$ImportRecordInfoCopyWith<$Res>? get lastRecord {
    if (_self.lastRecord == null) {
    return null;
  }

  return $ImportRecordInfoCopyWith<$Res>(_self.lastRecord!, (value) {
    return _then(_self.copyWith(lastRecord: value));
  });
}
}


/// Adds pattern-matching-related methods to [ImportStateInfo].
extension ImportStateInfoPatterns on ImportStateInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ImportStateInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ImportStateInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ImportStateInfo value)  $default,){
final _that = this;
switch (_that) {
case _ImportStateInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ImportStateInfo value)?  $default,){
final _that = this;
switch (_that) {
case _ImportStateInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String owner,  String source,  String title,  String stage,  bool stopping,  bool discovering,  bool measurable,  PlatformInt64 filesDone,  PlatformInt64 filesTotal,  PlatformInt64 bytesDone,  PlatformInt64 bytesTotal,  PlatformInt64 imported,  PlatformInt64 alreadyThere,  PlatformInt64 failed,  PlatformInt64 sent,  String? note,  double fraction,  int workers,  int maxWorkers,  String? error,  bool stopped,  String outcome,  List<String> problems,  List<ImportFileInfo> files,  ImportRecordInfo? lastRecord,  List<ImportStatInfo> extra)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ImportStateInfo() when $default != null:
return $default(_that.owner,_that.source,_that.title,_that.stage,_that.stopping,_that.discovering,_that.measurable,_that.filesDone,_that.filesTotal,_that.bytesDone,_that.bytesTotal,_that.imported,_that.alreadyThere,_that.failed,_that.sent,_that.note,_that.fraction,_that.workers,_that.maxWorkers,_that.error,_that.stopped,_that.outcome,_that.problems,_that.files,_that.lastRecord,_that.extra);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String owner,  String source,  String title,  String stage,  bool stopping,  bool discovering,  bool measurable,  PlatformInt64 filesDone,  PlatformInt64 filesTotal,  PlatformInt64 bytesDone,  PlatformInt64 bytesTotal,  PlatformInt64 imported,  PlatformInt64 alreadyThere,  PlatformInt64 failed,  PlatformInt64 sent,  String? note,  double fraction,  int workers,  int maxWorkers,  String? error,  bool stopped,  String outcome,  List<String> problems,  List<ImportFileInfo> files,  ImportRecordInfo? lastRecord,  List<ImportStatInfo> extra)  $default,) {final _that = this;
switch (_that) {
case _ImportStateInfo():
return $default(_that.owner,_that.source,_that.title,_that.stage,_that.stopping,_that.discovering,_that.measurable,_that.filesDone,_that.filesTotal,_that.bytesDone,_that.bytesTotal,_that.imported,_that.alreadyThere,_that.failed,_that.sent,_that.note,_that.fraction,_that.workers,_that.maxWorkers,_that.error,_that.stopped,_that.outcome,_that.problems,_that.files,_that.lastRecord,_that.extra);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String owner,  String source,  String title,  String stage,  bool stopping,  bool discovering,  bool measurable,  PlatformInt64 filesDone,  PlatformInt64 filesTotal,  PlatformInt64 bytesDone,  PlatformInt64 bytesTotal,  PlatformInt64 imported,  PlatformInt64 alreadyThere,  PlatformInt64 failed,  PlatformInt64 sent,  String? note,  double fraction,  int workers,  int maxWorkers,  String? error,  bool stopped,  String outcome,  List<String> problems,  List<ImportFileInfo> files,  ImportRecordInfo? lastRecord,  List<ImportStatInfo> extra)?  $default,) {final _that = this;
switch (_that) {
case _ImportStateInfo() when $default != null:
return $default(_that.owner,_that.source,_that.title,_that.stage,_that.stopping,_that.discovering,_that.measurable,_that.filesDone,_that.filesTotal,_that.bytesDone,_that.bytesTotal,_that.imported,_that.alreadyThere,_that.failed,_that.sent,_that.note,_that.fraction,_that.workers,_that.maxWorkers,_that.error,_that.stopped,_that.outcome,_that.problems,_that.files,_that.lastRecord,_that.extra);case _:
  return null;

}
}

}

/// @nodoc


class _ImportStateInfo implements ImportStateInfo {
  const _ImportStateInfo({required this.owner, required this.source, required this.title, required this.stage, required this.stopping, required this.discovering, required this.measurable, required this.filesDone, required this.filesTotal, required this.bytesDone, required this.bytesTotal, required this.imported, required this.alreadyThere, required this.failed, required this.sent, this.note, required this.fraction, required this.workers, required this.maxWorkers, this.error, required this.stopped, required this.outcome, required  List<String> problems, required  List<ImportFileInfo> files, this.lastRecord, required  List<ImportStatInfo> extra}): _problems = problems,_files = files,_extra = extra;
  

@override final  String owner;
@override final  String source;
@override final  String title;
@override final  String stage;
@override final  bool stopping;
@override final  bool discovering;
@override final  bool measurable;
@override final  PlatformInt64 filesDone;
@override final  PlatformInt64 filesTotal;
@override final  PlatformInt64 bytesDone;
@override final  PlatformInt64 bytesTotal;
@override final  PlatformInt64 imported;
@override final  PlatformInt64 alreadyThere;
@override final  PlatformInt64 failed;
@override final  PlatformInt64 sent;
@override final  String? note;
@override final  double fraction;
@override final  int workers;
@override final  int maxWorkers;
@override final  String? error;
@override final  bool stopped;
@override final  String outcome;
 final  List<String> _problems;
@override List<String> get problems {
  if (_problems is EqualUnmodifiableListView) return _problems;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_problems);
}

 final  List<ImportFileInfo> _files;
@override List<ImportFileInfo> get files {
  if (_files is EqualUnmodifiableListView) return _files;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_files);
}

@override final  ImportRecordInfo? lastRecord;
 final  List<ImportStatInfo> _extra;
@override List<ImportStatInfo> get extra {
  if (_extra is EqualUnmodifiableListView) return _extra;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_extra);
}


/// Create a copy of ImportStateInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ImportStateInfoCopyWith<_ImportStateInfo> get copyWith => __$ImportStateInfoCopyWithImpl<_ImportStateInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ImportStateInfo&&(identical(other.owner, owner) || other.owner == owner)&&(identical(other.source, source) || other.source == source)&&(identical(other.title, title) || other.title == title)&&(identical(other.stage, stage) || other.stage == stage)&&(identical(other.stopping, stopping) || other.stopping == stopping)&&(identical(other.discovering, discovering) || other.discovering == discovering)&&(identical(other.measurable, measurable) || other.measurable == measurable)&&(identical(other.filesDone, filesDone) || other.filesDone == filesDone)&&(identical(other.filesTotal, filesTotal) || other.filesTotal == filesTotal)&&(identical(other.bytesDone, bytesDone) || other.bytesDone == bytesDone)&&(identical(other.bytesTotal, bytesTotal) || other.bytesTotal == bytesTotal)&&(identical(other.imported, imported) || other.imported == imported)&&(identical(other.alreadyThere, alreadyThere) || other.alreadyThere == alreadyThere)&&(identical(other.failed, failed) || other.failed == failed)&&(identical(other.sent, sent) || other.sent == sent)&&(identical(other.note, note) || other.note == note)&&(identical(other.fraction, fraction) || other.fraction == fraction)&&(identical(other.workers, workers) || other.workers == workers)&&(identical(other.maxWorkers, maxWorkers) || other.maxWorkers == maxWorkers)&&(identical(other.error, error) || other.error == error)&&(identical(other.stopped, stopped) || other.stopped == stopped)&&(identical(other.outcome, outcome) || other.outcome == outcome)&&const DeepCollectionEquality().equals(other.problems, _problems)&&const DeepCollectionEquality().equals(other.files, _files)&&(identical(other.lastRecord, lastRecord) || other.lastRecord == lastRecord)&&const DeepCollectionEquality().equals(other.extra, _extra));
}


@override
int get hashCode {
    return Object.hashAll([runtimeType,owner,source,title,stage,stopping,discovering,measurable,filesDone,filesTotal,bytesDone,bytesTotal,imported,alreadyThere,failed,sent,note,fraction,workers,maxWorkers,error,stopped,outcome,const DeepCollectionEquality().hash(_problems),const DeepCollectionEquality().hash(_files),lastRecord,const DeepCollectionEquality().hash(_extra)]);
}

@override
String toString() {
    return 'ImportStateInfo(owner: $owner, source: $source, title: $title, stage: $stage, stopping: $stopping, discovering: $discovering, measurable: $measurable, filesDone: $filesDone, filesTotal: $filesTotal, bytesDone: $bytesDone, bytesTotal: $bytesTotal, imported: $imported, alreadyThere: $alreadyThere, failed: $failed, sent: $sent, note: $note, fraction: $fraction, workers: $workers, maxWorkers: $maxWorkers, error: $error, stopped: $stopped, outcome: $outcome, problems: $problems, files: $files, lastRecord: $lastRecord, extra: $extra)';
}


}

/// @nodoc
abstract mixin class _$ImportStateInfoCopyWith<$Res> implements $ImportStateInfoCopyWith<$Res> {
  factory _$ImportStateInfoCopyWith(_ImportStateInfo value, $Res Function(_ImportStateInfo) _then) = __$ImportStateInfoCopyWithImpl;
@override @useResult
$Res call({
 String owner, String source, String title, String stage, bool stopping, bool discovering, bool measurable, PlatformInt64 filesDone, PlatformInt64 filesTotal, PlatformInt64 bytesDone, PlatformInt64 bytesTotal, PlatformInt64 imported, PlatformInt64 alreadyThere, PlatformInt64 failed, PlatformInt64 sent, String? note, double fraction, int workers, int maxWorkers, String? error, bool stopped, String outcome, List<String> problems, List<ImportFileInfo> files, ImportRecordInfo? lastRecord, List<ImportStatInfo> extra
});


@override $ImportRecordInfoCopyWith<$Res>? get lastRecord;

}
/// @nodoc
class __$ImportStateInfoCopyWithImpl<$Res>
    implements _$ImportStateInfoCopyWith<$Res> {
  __$ImportStateInfoCopyWithImpl(this._self, this._then);

  final _ImportStateInfo _self;
  final $Res Function(_ImportStateInfo) _then;

/// Create a copy of ImportStateInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? owner = null,Object? source = null,Object? title = null,Object? stage = null,Object? stopping = null,Object? discovering = null,Object? measurable = null,Object? filesDone = null,Object? filesTotal = null,Object? bytesDone = null,Object? bytesTotal = null,Object? imported = null,Object? alreadyThere = null,Object? failed = null,Object? sent = null,Object? note = freezed,Object? fraction = null,Object? workers = null,Object? maxWorkers = null,Object? error = freezed,Object? stopped = null,Object? outcome = null,Object? problems = null,Object? files = null,Object? lastRecord = freezed,Object? extra = null,}) {
  return _then(_ImportStateInfo(
owner: null == owner ? _self.owner : owner // ignore: cast_nullable_to_non_nullable
as String,source: null == source ? _self.source : source // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,stage: null == stage ? _self.stage : stage // ignore: cast_nullable_to_non_nullable
as String,stopping: null == stopping ? _self.stopping : stopping // ignore: cast_nullable_to_non_nullable
as bool,discovering: null == discovering ? _self.discovering : discovering // ignore: cast_nullable_to_non_nullable
as bool,measurable: null == measurable ? _self.measurable : measurable // ignore: cast_nullable_to_non_nullable
as bool,filesDone: null == filesDone ? _self.filesDone : filesDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64,filesTotal: null == filesTotal ? _self.filesTotal : filesTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytesDone: null == bytesDone ? _self.bytesDone : bytesDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytesTotal: null == bytesTotal ? _self.bytesTotal : bytesTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64,imported: null == imported ? _self.imported : imported // ignore: cast_nullable_to_non_nullable
as PlatformInt64,alreadyThere: null == alreadyThere ? _self.alreadyThere : alreadyThere // ignore: cast_nullable_to_non_nullable
as PlatformInt64,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,sent: null == sent ? _self.sent : sent // ignore: cast_nullable_to_non_nullable
as PlatformInt64,note: freezed == note ? _self.note : note // ignore: cast_nullable_to_non_nullable
as String?,fraction: null == fraction ? _self.fraction : fraction // ignore: cast_nullable_to_non_nullable
as double,workers: null == workers ? _self.workers : workers // ignore: cast_nullable_to_non_nullable
as int,maxWorkers: null == maxWorkers ? _self.maxWorkers : maxWorkers // ignore: cast_nullable_to_non_nullable
as int,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,stopped: null == stopped ? _self.stopped : stopped // ignore: cast_nullable_to_non_nullable
as bool,outcome: null == outcome ? _self.outcome : outcome // ignore: cast_nullable_to_non_nullable
as String,problems: null == problems ? _self._problems : problems // ignore: cast_nullable_to_non_nullable
as List<String>,files: null == files ? _self._files : files // ignore: cast_nullable_to_non_nullable
as List<ImportFileInfo>,lastRecord: freezed == lastRecord ? _self.lastRecord : lastRecord // ignore: cast_nullable_to_non_nullable
as ImportRecordInfo?,extra: null == extra ? _self._extra : extra // ignore: cast_nullable_to_non_nullable
as List<ImportStatInfo>,
  ));
}

/// Create a copy of ImportStateInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$ImportRecordInfoCopyWith<$Res>? get lastRecord {
    if (_self.lastRecord == null) {
    return null;
  }

  return $ImportRecordInfoCopyWith<$Res>(_self.lastRecord!, (value) {
    return _then(_self.copyWith(lastRecord: value));
  });
}
}

/// @nodoc
mixin _$IndexProgress {

 PlatformInt64 get done; PlatformInt64 get total;
/// Create a copy of IndexProgress
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$IndexProgressCopyWith<IndexProgress> get copyWith => _$IndexProgressCopyWithImpl<IndexProgress>(this as IndexProgress, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as IndexProgress;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is IndexProgress&&(identical(other.done, _this.done) || other.done == _this.done)&&(identical(other.total, _this.total) || other.total == _this.total));
}


@override
int get hashCode {
  final _this = this as IndexProgress;
  return Object.hash(runtimeType,_this.done,_this.total);
}

@override
String toString() {
  final _this = this as IndexProgress;
  return 'IndexProgress(done: ${_this.done}, total: ${_this.total})';
}


}

/// @nodoc
abstract mixin class $IndexProgressCopyWith<$Res>  {
  factory $IndexProgressCopyWith(IndexProgress value, $Res Function(IndexProgress) _then) = _$IndexProgressCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 done, PlatformInt64 total
});




}
/// @nodoc
class _$IndexProgressCopyWithImpl<$Res>
    implements $IndexProgressCopyWith<$Res> {
  _$IndexProgressCopyWithImpl(this._self, this._then);

  final IndexProgress _self;
  final $Res Function(IndexProgress) _then;

/// Create a copy of IndexProgress
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? done = null,Object? total = null,}) {
  return _then(IndexProgress(
done: null == done ? _self.done : done // ignore: cast_nullable_to_non_nullable
as PlatformInt64,total: null == total ? _self.total : total // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [IndexProgress].
extension IndexProgressPatterns on IndexProgress {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _IndexProgress value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _IndexProgress() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _IndexProgress value)  $default,){
final _that = this;
switch (_that) {
case _IndexProgress():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _IndexProgress value)?  $default,){
final _that = this;
switch (_that) {
case _IndexProgress() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 done,  PlatformInt64 total)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _IndexProgress() when $default != null:
return $default(_that.done,_that.total);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 done,  PlatformInt64 total)  $default,) {final _that = this;
switch (_that) {
case _IndexProgress():
return $default(_that.done,_that.total);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 done,  PlatformInt64 total)?  $default,) {final _that = this;
switch (_that) {
case _IndexProgress() when $default != null:
return $default(_that.done,_that.total);case _:
  return null;

}
}

}

/// @nodoc


class _IndexProgress implements IndexProgress {
  const _IndexProgress({required this.done, required this.total});
  

@override final  PlatformInt64 done;
@override final  PlatformInt64 total;

/// Create a copy of IndexProgress
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$IndexProgressCopyWith<_IndexProgress> get copyWith => __$IndexProgressCopyWithImpl<_IndexProgress>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _IndexProgress&&(identical(other.done, done) || other.done == done)&&(identical(other.total, total) || other.total == total));
}


@override
int get hashCode {
    return Object.hash(runtimeType,done,total);
}

@override
String toString() {
    return 'IndexProgress(done: $done, total: $total)';
}


}

/// @nodoc
abstract mixin class _$IndexProgressCopyWith<$Res> implements $IndexProgressCopyWith<$Res> {
  factory _$IndexProgressCopyWith(_IndexProgress value, $Res Function(_IndexProgress) _then) = __$IndexProgressCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 done, PlatformInt64 total
});




}
/// @nodoc
class __$IndexProgressCopyWithImpl<$Res>
    implements _$IndexProgressCopyWith<$Res> {
  __$IndexProgressCopyWithImpl(this._self, this._then);

  final _IndexProgress _self;
  final $Res Function(_IndexProgress) _then;

/// Create a copy of IndexProgress
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? done = null,Object? total = null,}) {
  return _then(_IndexProgress(
done: null == done ? _self.done : done // ignore: cast_nullable_to_non_nullable
as PlatformInt64,total: null == total ? _self.total : total // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$KeyRange {

 String? get from; String? get to;
/// Create a copy of KeyRange
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$KeyRangeCopyWith<KeyRange> get copyWith => _$KeyRangeCopyWithImpl<KeyRange>(this as KeyRange, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as KeyRange;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is KeyRange&&(identical(other.from, _this.from) || other.from == _this.from)&&(identical(other.to, _this.to) || other.to == _this.to));
}


@override
int get hashCode {
  final _this = this as KeyRange;
  return Object.hash(runtimeType,_this.from,_this.to);
}

@override
String toString() {
  final _this = this as KeyRange;
  return 'KeyRange(from: ${_this.from}, to: ${_this.to})';
}


}

/// @nodoc
abstract mixin class $KeyRangeCopyWith<$Res>  {
  factory $KeyRangeCopyWith(KeyRange value, $Res Function(KeyRange) _then) = _$KeyRangeCopyWithImpl;
@useResult
$Res call({
 String? from, String? to
});




}
/// @nodoc
class _$KeyRangeCopyWithImpl<$Res>
    implements $KeyRangeCopyWith<$Res> {
  _$KeyRangeCopyWithImpl(this._self, this._then);

  final KeyRange _self;
  final $Res Function(KeyRange) _then;

/// Create a copy of KeyRange
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? from = freezed,Object? to = freezed,}) {
  return _then(KeyRange(
from: freezed == from ? _self.from : from // ignore: cast_nullable_to_non_nullable
as String?,to: freezed == to ? _self.to : to // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [KeyRange].
extension KeyRangePatterns on KeyRange {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _KeyRange value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _KeyRange() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _KeyRange value)  $default,){
final _that = this;
switch (_that) {
case _KeyRange():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _KeyRange value)?  $default,){
final _that = this;
switch (_that) {
case _KeyRange() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String? from,  String? to)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _KeyRange() when $default != null:
return $default(_that.from,_that.to);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String? from,  String? to)  $default,) {final _that = this;
switch (_that) {
case _KeyRange():
return $default(_that.from,_that.to);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String? from,  String? to)?  $default,) {final _that = this;
switch (_that) {
case _KeyRange() when $default != null:
return $default(_that.from,_that.to);case _:
  return null;

}
}

}

/// @nodoc


class _KeyRange implements KeyRange {
  const _KeyRange({this.from, this.to});
  

@override final  String? from;
@override final  String? to;

/// Create a copy of KeyRange
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$KeyRangeCopyWith<_KeyRange> get copyWith => __$KeyRangeCopyWithImpl<_KeyRange>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _KeyRange&&(identical(other.from, from) || other.from == from)&&(identical(other.to, to) || other.to == to));
}


@override
int get hashCode {
    return Object.hash(runtimeType,from,to);
}

@override
String toString() {
    return 'KeyRange(from: $from, to: $to)';
}


}

/// @nodoc
abstract mixin class _$KeyRangeCopyWith<$Res> implements $KeyRangeCopyWith<$Res> {
  factory _$KeyRangeCopyWith(_KeyRange value, $Res Function(_KeyRange) _then) = __$KeyRangeCopyWithImpl;
@override @useResult
$Res call({
 String? from, String? to
});




}
/// @nodoc
class __$KeyRangeCopyWithImpl<$Res>
    implements _$KeyRangeCopyWith<$Res> {
  __$KeyRangeCopyWithImpl(this._self, this._then);

  final _KeyRange _self;
  final $Res Function(_KeyRange) _then;

/// Create a copy of KeyRange
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? from = freezed,Object? to = freezed,}) {
  return _then(_KeyRange(
from: freezed == from ? _self.from : from // ignore: cast_nullable_to_non_nullable
as String?,to: freezed == to ? _self.to : to // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$LibraryInfo {

 String get id; String get name; String get navLabel; bool get isMain; bool get isSide; bool get isHidden;
/// Create a copy of LibraryInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$LibraryInfoCopyWith<LibraryInfo> get copyWith => _$LibraryInfoCopyWithImpl<LibraryInfo>(this as LibraryInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as LibraryInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is LibraryInfo&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.name, _this.name) || other.name == _this.name)&&(identical(other.navLabel, _this.navLabel) || other.navLabel == _this.navLabel)&&(identical(other.isMain, _this.isMain) || other.isMain == _this.isMain)&&(identical(other.isSide, _this.isSide) || other.isSide == _this.isSide)&&(identical(other.isHidden, _this.isHidden) || other.isHidden == _this.isHidden));
}


@override
int get hashCode {
  final _this = this as LibraryInfo;
  return Object.hash(runtimeType,_this.id,_this.name,_this.navLabel,_this.isMain,_this.isSide,_this.isHidden);
}

@override
String toString() {
  final _this = this as LibraryInfo;
  return 'LibraryInfo(id: ${_this.id}, name: ${_this.name}, navLabel: ${_this.navLabel}, isMain: ${_this.isMain}, isSide: ${_this.isSide}, isHidden: ${_this.isHidden})';
}


}

/// @nodoc
abstract mixin class $LibraryInfoCopyWith<$Res>  {
  factory $LibraryInfoCopyWith(LibraryInfo value, $Res Function(LibraryInfo) _then) = _$LibraryInfoCopyWithImpl;
@useResult
$Res call({
 String id, String name, String navLabel, bool isMain, bool isSide, bool isHidden
});




}
/// @nodoc
class _$LibraryInfoCopyWithImpl<$Res>
    implements $LibraryInfoCopyWith<$Res> {
  _$LibraryInfoCopyWithImpl(this._self, this._then);

  final LibraryInfo _self;
  final $Res Function(LibraryInfo) _then;

/// Create a copy of LibraryInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? id = null,Object? name = null,Object? navLabel = null,Object? isMain = null,Object? isSide = null,Object? isHidden = null,}) {
  return _then(LibraryInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,navLabel: null == navLabel ? _self.navLabel : navLabel // ignore: cast_nullable_to_non_nullable
as String,isMain: null == isMain ? _self.isMain : isMain // ignore: cast_nullable_to_non_nullable
as bool,isSide: null == isSide ? _self.isSide : isSide // ignore: cast_nullable_to_non_nullable
as bool,isHidden: null == isHidden ? _self.isHidden : isHidden // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [LibraryInfo].
extension LibraryInfoPatterns on LibraryInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _LibraryInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _LibraryInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _LibraryInfo value)  $default,){
final _that = this;
switch (_that) {
case _LibraryInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _LibraryInfo value)?  $default,){
final _that = this;
switch (_that) {
case _LibraryInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String id,  String name,  String navLabel,  bool isMain,  bool isSide,  bool isHidden)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _LibraryInfo() when $default != null:
return $default(_that.id,_that.name,_that.navLabel,_that.isMain,_that.isSide,_that.isHidden);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String id,  String name,  String navLabel,  bool isMain,  bool isSide,  bool isHidden)  $default,) {final _that = this;
switch (_that) {
case _LibraryInfo():
return $default(_that.id,_that.name,_that.navLabel,_that.isMain,_that.isSide,_that.isHidden);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String id,  String name,  String navLabel,  bool isMain,  bool isSide,  bool isHidden)?  $default,) {final _that = this;
switch (_that) {
case _LibraryInfo() when $default != null:
return $default(_that.id,_that.name,_that.navLabel,_that.isMain,_that.isSide,_that.isHidden);case _:
  return null;

}
}

}

/// @nodoc


class _LibraryInfo implements LibraryInfo {
  const _LibraryInfo({required this.id, required this.name, required this.navLabel, required this.isMain, required this.isSide, required this.isHidden});
  

@override final  String id;
@override final  String name;
@override final  String navLabel;
@override final  bool isMain;
@override final  bool isSide;
@override final  bool isHidden;

/// Create a copy of LibraryInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$LibraryInfoCopyWith<_LibraryInfo> get copyWith => __$LibraryInfoCopyWithImpl<_LibraryInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _LibraryInfo&&(identical(other.id, id) || other.id == id)&&(identical(other.name, name) || other.name == name)&&(identical(other.navLabel, navLabel) || other.navLabel == navLabel)&&(identical(other.isMain, isMain) || other.isMain == isMain)&&(identical(other.isSide, isSide) || other.isSide == isSide)&&(identical(other.isHidden, isHidden) || other.isHidden == isHidden));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,name,navLabel,isMain,isSide,isHidden);
}

@override
String toString() {
    return 'LibraryInfo(id: $id, name: $name, navLabel: $navLabel, isMain: $isMain, isSide: $isSide, isHidden: $isHidden)';
}


}

/// @nodoc
abstract mixin class _$LibraryInfoCopyWith<$Res> implements $LibraryInfoCopyWith<$Res> {
  factory _$LibraryInfoCopyWith(_LibraryInfo value, $Res Function(_LibraryInfo) _then) = __$LibraryInfoCopyWithImpl;
@override @useResult
$Res call({
 String id, String name, String navLabel, bool isMain, bool isSide, bool isHidden
});




}
/// @nodoc
class __$LibraryInfoCopyWithImpl<$Res>
    implements _$LibraryInfoCopyWith<$Res> {
  __$LibraryInfoCopyWithImpl(this._self, this._then);

  final _LibraryInfo _self;
  final $Res Function(_LibraryInfo) _then;

/// Create a copy of LibraryInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? name = null,Object? navLabel = null,Object? isMain = null,Object? isSide = null,Object? isHidden = null,}) {
  return _then(_LibraryInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,navLabel: null == navLabel ? _self.navLabel : navLabel // ignore: cast_nullable_to_non_nullable
as String,isMain: null == isMain ? _self.isMain : isMain // ignore: cast_nullable_to_non_nullable
as bool,isSide: null == isSide ? _self.isSide : isSide // ignore: cast_nullable_to_non_nullable
as bool,isHidden: null == isHidden ? _self.isHidden : isHidden // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$MadeLinkInfo {

 String get url; String? get passcode;
/// Create a copy of MadeLinkInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MadeLinkInfoCopyWith<MadeLinkInfo> get copyWith => _$MadeLinkInfoCopyWithImpl<MadeLinkInfo>(this as MadeLinkInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as MadeLinkInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MadeLinkInfo&&(identical(other.url, _this.url) || other.url == _this.url)&&(identical(other.passcode, _this.passcode) || other.passcode == _this.passcode));
}


@override
int get hashCode {
  final _this = this as MadeLinkInfo;
  return Object.hash(runtimeType,_this.url,_this.passcode);
}

@override
String toString() {
  final _this = this as MadeLinkInfo;
  return 'MadeLinkInfo(url: ${_this.url}, passcode: ${_this.passcode})';
}


}

/// @nodoc
abstract mixin class $MadeLinkInfoCopyWith<$Res>  {
  factory $MadeLinkInfoCopyWith(MadeLinkInfo value, $Res Function(MadeLinkInfo) _then) = _$MadeLinkInfoCopyWithImpl;
@useResult
$Res call({
 String url, String? passcode
});




}
/// @nodoc
class _$MadeLinkInfoCopyWithImpl<$Res>
    implements $MadeLinkInfoCopyWith<$Res> {
  _$MadeLinkInfoCopyWithImpl(this._self, this._then);

  final MadeLinkInfo _self;
  final $Res Function(MadeLinkInfo) _then;

/// Create a copy of MadeLinkInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? url = null,Object? passcode = freezed,}) {
  return _then(MadeLinkInfo(
url: null == url ? _self.url : url // ignore: cast_nullable_to_non_nullable
as String,passcode: freezed == passcode ? _self.passcode : passcode // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [MadeLinkInfo].
extension MadeLinkInfoPatterns on MadeLinkInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _MadeLinkInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _MadeLinkInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _MadeLinkInfo value)  $default,){
final _that = this;
switch (_that) {
case _MadeLinkInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _MadeLinkInfo value)?  $default,){
final _that = this;
switch (_that) {
case _MadeLinkInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String url,  String? passcode)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _MadeLinkInfo() when $default != null:
return $default(_that.url,_that.passcode);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String url,  String? passcode)  $default,) {final _that = this;
switch (_that) {
case _MadeLinkInfo():
return $default(_that.url,_that.passcode);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String url,  String? passcode)?  $default,) {final _that = this;
switch (_that) {
case _MadeLinkInfo() when $default != null:
return $default(_that.url,_that.passcode);case _:
  return null;

}
}

}

/// @nodoc


class _MadeLinkInfo implements MadeLinkInfo {
  const _MadeLinkInfo({required this.url, this.passcode});
  

@override final  String url;
@override final  String? passcode;

/// Create a copy of MadeLinkInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$MadeLinkInfoCopyWith<_MadeLinkInfo> get copyWith => __$MadeLinkInfoCopyWithImpl<_MadeLinkInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _MadeLinkInfo&&(identical(other.url, url) || other.url == url)&&(identical(other.passcode, passcode) || other.passcode == passcode));
}


@override
int get hashCode {
    return Object.hash(runtimeType,url,passcode);
}

@override
String toString() {
    return 'MadeLinkInfo(url: $url, passcode: $passcode)';
}


}

/// @nodoc
abstract mixin class _$MadeLinkInfoCopyWith<$Res> implements $MadeLinkInfoCopyWith<$Res> {
  factory _$MadeLinkInfoCopyWith(_MadeLinkInfo value, $Res Function(_MadeLinkInfo) _then) = __$MadeLinkInfoCopyWithImpl;
@override @useResult
$Res call({
 String url, String? passcode
});




}
/// @nodoc
class __$MadeLinkInfoCopyWithImpl<$Res>
    implements _$MadeLinkInfoCopyWith<$Res> {
  __$MadeLinkInfoCopyWithImpl(this._self, this._then);

  final _MadeLinkInfo _self;
  final $Res Function(_MadeLinkInfo) _then;

/// Create a copy of MadeLinkInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? url = null,Object? passcode = freezed,}) {
  return _then(_MadeLinkInfo(
url: null == url ? _self.url : url // ignore: cast_nullable_to_non_nullable
as String,passcode: freezed == passcode ? _self.passcode : passcode // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$MirrorBehindInfo {

 PlatformInt64? get versions; PlatformInt64 get files; PlatformInt64 get bytes; PlatformInt64? get items; bool get current; bool get cached; PlatformInt64? get seenAt;
/// Create a copy of MirrorBehindInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MirrorBehindInfoCopyWith<MirrorBehindInfo> get copyWith => _$MirrorBehindInfoCopyWithImpl<MirrorBehindInfo>(this as MirrorBehindInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as MirrorBehindInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MirrorBehindInfo&&(identical(other.versions, _this.versions) || other.versions == _this.versions)&&(identical(other.files, _this.files) || other.files == _this.files)&&(identical(other.bytes, _this.bytes) || other.bytes == _this.bytes)&&(identical(other.items, _this.items) || other.items == _this.items)&&(identical(other.current, _this.current) || other.current == _this.current)&&(identical(other.cached, _this.cached) || other.cached == _this.cached)&&(identical(other.seenAt, _this.seenAt) || other.seenAt == _this.seenAt));
}


@override
int get hashCode {
  final _this = this as MirrorBehindInfo;
  return Object.hash(runtimeType,_this.versions,_this.files,_this.bytes,_this.items,_this.current,_this.cached,_this.seenAt);
}

@override
String toString() {
  final _this = this as MirrorBehindInfo;
  return 'MirrorBehindInfo(versions: ${_this.versions}, files: ${_this.files}, bytes: ${_this.bytes}, items: ${_this.items}, current: ${_this.current}, cached: ${_this.cached}, seenAt: ${_this.seenAt})';
}


}

/// @nodoc
abstract mixin class $MirrorBehindInfoCopyWith<$Res>  {
  factory $MirrorBehindInfoCopyWith(MirrorBehindInfo value, $Res Function(MirrorBehindInfo) _then) = _$MirrorBehindInfoCopyWithImpl;
@useResult
$Res call({
 PlatformInt64? versions, PlatformInt64 files, PlatformInt64 bytes, PlatformInt64? items, bool current, bool cached, PlatformInt64? seenAt
});




}
/// @nodoc
class _$MirrorBehindInfoCopyWithImpl<$Res>
    implements $MirrorBehindInfoCopyWith<$Res> {
  _$MirrorBehindInfoCopyWithImpl(this._self, this._then);

  final MirrorBehindInfo _self;
  final $Res Function(MirrorBehindInfo) _then;

/// Create a copy of MirrorBehindInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? versions = freezed,Object? files = null,Object? bytes = null,Object? items = freezed,Object? current = null,Object? cached = null,Object? seenAt = freezed,}) {
  return _then(MirrorBehindInfo(
versions: freezed == versions ? _self.versions : versions // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,files: null == files ? _self.files : files // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,items: freezed == items ? _self.items : items // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,current: null == current ? _self.current : current // ignore: cast_nullable_to_non_nullable
as bool,cached: null == cached ? _self.cached : cached // ignore: cast_nullable_to_non_nullable
as bool,seenAt: freezed == seenAt ? _self.seenAt : seenAt // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}

}


/// Adds pattern-matching-related methods to [MirrorBehindInfo].
extension MirrorBehindInfoPatterns on MirrorBehindInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _MirrorBehindInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _MirrorBehindInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _MirrorBehindInfo value)  $default,){
final _that = this;
switch (_that) {
case _MirrorBehindInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _MirrorBehindInfo value)?  $default,){
final _that = this;
switch (_that) {
case _MirrorBehindInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64? versions,  PlatformInt64 files,  PlatformInt64 bytes,  PlatformInt64? items,  bool current,  bool cached,  PlatformInt64? seenAt)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _MirrorBehindInfo() when $default != null:
return $default(_that.versions,_that.files,_that.bytes,_that.items,_that.current,_that.cached,_that.seenAt);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64? versions,  PlatformInt64 files,  PlatformInt64 bytes,  PlatformInt64? items,  bool current,  bool cached,  PlatformInt64? seenAt)  $default,) {final _that = this;
switch (_that) {
case _MirrorBehindInfo():
return $default(_that.versions,_that.files,_that.bytes,_that.items,_that.current,_that.cached,_that.seenAt);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64? versions,  PlatformInt64 files,  PlatformInt64 bytes,  PlatformInt64? items,  bool current,  bool cached,  PlatformInt64? seenAt)?  $default,) {final _that = this;
switch (_that) {
case _MirrorBehindInfo() when $default != null:
return $default(_that.versions,_that.files,_that.bytes,_that.items,_that.current,_that.cached,_that.seenAt);case _:
  return null;

}
}

}

/// @nodoc


class _MirrorBehindInfo implements MirrorBehindInfo {
  const _MirrorBehindInfo({this.versions, required this.files, required this.bytes, this.items, required this.current, required this.cached, this.seenAt});
  

@override final  PlatformInt64? versions;
@override final  PlatformInt64 files;
@override final  PlatformInt64 bytes;
@override final  PlatformInt64? items;
@override final  bool current;
@override final  bool cached;
@override final  PlatformInt64? seenAt;

/// Create a copy of MirrorBehindInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$MirrorBehindInfoCopyWith<_MirrorBehindInfo> get copyWith => __$MirrorBehindInfoCopyWithImpl<_MirrorBehindInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _MirrorBehindInfo&&(identical(other.versions, versions) || other.versions == versions)&&(identical(other.files, files) || other.files == files)&&(identical(other.bytes, bytes) || other.bytes == bytes)&&(identical(other.items, items) || other.items == items)&&(identical(other.current, current) || other.current == current)&&(identical(other.cached, cached) || other.cached == cached)&&(identical(other.seenAt, seenAt) || other.seenAt == seenAt));
}


@override
int get hashCode {
    return Object.hash(runtimeType,versions,files,bytes,items,current,cached,seenAt);
}

@override
String toString() {
    return 'MirrorBehindInfo(versions: $versions, files: $files, bytes: $bytes, items: $items, current: $current, cached: $cached, seenAt: $seenAt)';
}


}

/// @nodoc
abstract mixin class _$MirrorBehindInfoCopyWith<$Res> implements $MirrorBehindInfoCopyWith<$Res> {
  factory _$MirrorBehindInfoCopyWith(_MirrorBehindInfo value, $Res Function(_MirrorBehindInfo) _then) = __$MirrorBehindInfoCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64? versions, PlatformInt64 files, PlatformInt64 bytes, PlatformInt64? items, bool current, bool cached, PlatformInt64? seenAt
});




}
/// @nodoc
class __$MirrorBehindInfoCopyWithImpl<$Res>
    implements _$MirrorBehindInfoCopyWith<$Res> {
  __$MirrorBehindInfoCopyWithImpl(this._self, this._then);

  final _MirrorBehindInfo _self;
  final $Res Function(_MirrorBehindInfo) _then;

/// Create a copy of MirrorBehindInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? versions = freezed,Object? files = null,Object? bytes = null,Object? items = freezed,Object? current = null,Object? cached = null,Object? seenAt = freezed,}) {
  return _then(_MirrorBehindInfo(
versions: freezed == versions ? _self.versions : versions // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,files: null == files ? _self.files : files // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,items: freezed == items ? _self.items : items // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,current: null == current ? _self.current : current // ignore: cast_nullable_to_non_nullable
as bool,cached: null == cached ? _self.cached : cached // ignore: cast_nullable_to_non_nullable
as bool,seenAt: freezed == seenAt ? _self.seenAt : seenAt // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}


}

/// @nodoc
mixin _$MirrorBrowseInfo {

 String get label; PlatformInt64? get head; PlatformInt64? get shownAt; PlatformInt64? get newest; bool get behind;
/// Create a copy of MirrorBrowseInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MirrorBrowseInfoCopyWith<MirrorBrowseInfo> get copyWith => _$MirrorBrowseInfoCopyWithImpl<MirrorBrowseInfo>(this as MirrorBrowseInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as MirrorBrowseInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MirrorBrowseInfo&&(identical(other.label, _this.label) || other.label == _this.label)&&(identical(other.head, _this.head) || other.head == _this.head)&&(identical(other.shownAt, _this.shownAt) || other.shownAt == _this.shownAt)&&(identical(other.newest, _this.newest) || other.newest == _this.newest)&&(identical(other.behind, _this.behind) || other.behind == _this.behind));
}


@override
int get hashCode {
  final _this = this as MirrorBrowseInfo;
  return Object.hash(runtimeType,_this.label,_this.head,_this.shownAt,_this.newest,_this.behind);
}

@override
String toString() {
  final _this = this as MirrorBrowseInfo;
  return 'MirrorBrowseInfo(label: ${_this.label}, head: ${_this.head}, shownAt: ${_this.shownAt}, newest: ${_this.newest}, behind: ${_this.behind})';
}


}

/// @nodoc
abstract mixin class $MirrorBrowseInfoCopyWith<$Res>  {
  factory $MirrorBrowseInfoCopyWith(MirrorBrowseInfo value, $Res Function(MirrorBrowseInfo) _then) = _$MirrorBrowseInfoCopyWithImpl;
@useResult
$Res call({
 String label, PlatformInt64? head, PlatformInt64? shownAt, PlatformInt64? newest, bool behind
});




}
/// @nodoc
class _$MirrorBrowseInfoCopyWithImpl<$Res>
    implements $MirrorBrowseInfoCopyWith<$Res> {
  _$MirrorBrowseInfoCopyWithImpl(this._self, this._then);

  final MirrorBrowseInfo _self;
  final $Res Function(MirrorBrowseInfo) _then;

/// Create a copy of MirrorBrowseInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? label = null,Object? head = freezed,Object? shownAt = freezed,Object? newest = freezed,Object? behind = null,}) {
  return _then(MirrorBrowseInfo(
label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,head: freezed == head ? _self.head : head // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,shownAt: freezed == shownAt ? _self.shownAt : shownAt // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,newest: freezed == newest ? _self.newest : newest // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,behind: null == behind ? _self.behind : behind // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [MirrorBrowseInfo].
extension MirrorBrowseInfoPatterns on MirrorBrowseInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _MirrorBrowseInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _MirrorBrowseInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _MirrorBrowseInfo value)  $default,){
final _that = this;
switch (_that) {
case _MirrorBrowseInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _MirrorBrowseInfo value)?  $default,){
final _that = this;
switch (_that) {
case _MirrorBrowseInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String label,  PlatformInt64? head,  PlatformInt64? shownAt,  PlatformInt64? newest,  bool behind)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _MirrorBrowseInfo() when $default != null:
return $default(_that.label,_that.head,_that.shownAt,_that.newest,_that.behind);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String label,  PlatformInt64? head,  PlatformInt64? shownAt,  PlatformInt64? newest,  bool behind)  $default,) {final _that = this;
switch (_that) {
case _MirrorBrowseInfo():
return $default(_that.label,_that.head,_that.shownAt,_that.newest,_that.behind);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String label,  PlatformInt64? head,  PlatformInt64? shownAt,  PlatformInt64? newest,  bool behind)?  $default,) {final _that = this;
switch (_that) {
case _MirrorBrowseInfo() when $default != null:
return $default(_that.label,_that.head,_that.shownAt,_that.newest,_that.behind);case _:
  return null;

}
}

}

/// @nodoc


class _MirrorBrowseInfo implements MirrorBrowseInfo {
  const _MirrorBrowseInfo({required this.label, this.head, this.shownAt, this.newest, required this.behind});
  

@override final  String label;
@override final  PlatformInt64? head;
@override final  PlatformInt64? shownAt;
@override final  PlatformInt64? newest;
@override final  bool behind;

/// Create a copy of MirrorBrowseInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$MirrorBrowseInfoCopyWith<_MirrorBrowseInfo> get copyWith => __$MirrorBrowseInfoCopyWithImpl<_MirrorBrowseInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _MirrorBrowseInfo&&(identical(other.label, label) || other.label == label)&&(identical(other.head, head) || other.head == head)&&(identical(other.shownAt, shownAt) || other.shownAt == shownAt)&&(identical(other.newest, newest) || other.newest == newest)&&(identical(other.behind, behind) || other.behind == behind));
}


@override
int get hashCode {
    return Object.hash(runtimeType,label,head,shownAt,newest,behind);
}

@override
String toString() {
    return 'MirrorBrowseInfo(label: $label, head: $head, shownAt: $shownAt, newest: $newest, behind: $behind)';
}


}

/// @nodoc
abstract mixin class _$MirrorBrowseInfoCopyWith<$Res> implements $MirrorBrowseInfoCopyWith<$Res> {
  factory _$MirrorBrowseInfoCopyWith(_MirrorBrowseInfo value, $Res Function(_MirrorBrowseInfo) _then) = __$MirrorBrowseInfoCopyWithImpl;
@override @useResult
$Res call({
 String label, PlatformInt64? head, PlatformInt64? shownAt, PlatformInt64? newest, bool behind
});




}
/// @nodoc
class __$MirrorBrowseInfoCopyWithImpl<$Res>
    implements _$MirrorBrowseInfoCopyWith<$Res> {
  __$MirrorBrowseInfoCopyWithImpl(this._self, this._then);

  final _MirrorBrowseInfo _self;
  final $Res Function(_MirrorBrowseInfo) _then;

/// Create a copy of MirrorBrowseInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? label = null,Object? head = freezed,Object? shownAt = freezed,Object? newest = freezed,Object? behind = null,}) {
  return _then(_MirrorBrowseInfo(
label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,head: freezed == head ? _self.head : head // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,shownAt: freezed == shownAt ? _self.shownAt : shownAt // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,newest: freezed == newest ? _self.newest : newest // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,behind: null == behind ? _self.behind : behind // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$MirrorCostInfo {

 PlatformInt64 get requests; PlatformInt64 get bytes; bool get needsAsking;
/// Create a copy of MirrorCostInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MirrorCostInfoCopyWith<MirrorCostInfo> get copyWith => _$MirrorCostInfoCopyWithImpl<MirrorCostInfo>(this as MirrorCostInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as MirrorCostInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MirrorCostInfo&&(identical(other.requests, _this.requests) || other.requests == _this.requests)&&(identical(other.bytes, _this.bytes) || other.bytes == _this.bytes)&&(identical(other.needsAsking, _this.needsAsking) || other.needsAsking == _this.needsAsking));
}


@override
int get hashCode {
  final _this = this as MirrorCostInfo;
  return Object.hash(runtimeType,_this.requests,_this.bytes,_this.needsAsking);
}

@override
String toString() {
  final _this = this as MirrorCostInfo;
  return 'MirrorCostInfo(requests: ${_this.requests}, bytes: ${_this.bytes}, needsAsking: ${_this.needsAsking})';
}


}

/// @nodoc
abstract mixin class $MirrorCostInfoCopyWith<$Res>  {
  factory $MirrorCostInfoCopyWith(MirrorCostInfo value, $Res Function(MirrorCostInfo) _then) = _$MirrorCostInfoCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 requests, PlatformInt64 bytes, bool needsAsking
});




}
/// @nodoc
class _$MirrorCostInfoCopyWithImpl<$Res>
    implements $MirrorCostInfoCopyWith<$Res> {
  _$MirrorCostInfoCopyWithImpl(this._self, this._then);

  final MirrorCostInfo _self;
  final $Res Function(MirrorCostInfo) _then;

/// Create a copy of MirrorCostInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? requests = null,Object? bytes = null,Object? needsAsking = null,}) {
  return _then(MirrorCostInfo(
requests: null == requests ? _self.requests : requests // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,needsAsking: null == needsAsking ? _self.needsAsking : needsAsking // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [MirrorCostInfo].
extension MirrorCostInfoPatterns on MirrorCostInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _MirrorCostInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _MirrorCostInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _MirrorCostInfo value)  $default,){
final _that = this;
switch (_that) {
case _MirrorCostInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _MirrorCostInfo value)?  $default,){
final _that = this;
switch (_that) {
case _MirrorCostInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 requests,  PlatformInt64 bytes,  bool needsAsking)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _MirrorCostInfo() when $default != null:
return $default(_that.requests,_that.bytes,_that.needsAsking);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 requests,  PlatformInt64 bytes,  bool needsAsking)  $default,) {final _that = this;
switch (_that) {
case _MirrorCostInfo():
return $default(_that.requests,_that.bytes,_that.needsAsking);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 requests,  PlatformInt64 bytes,  bool needsAsking)?  $default,) {final _that = this;
switch (_that) {
case _MirrorCostInfo() when $default != null:
return $default(_that.requests,_that.bytes,_that.needsAsking);case _:
  return null;

}
}

}

/// @nodoc


class _MirrorCostInfo implements MirrorCostInfo {
  const _MirrorCostInfo({required this.requests, required this.bytes, required this.needsAsking});
  

@override final  PlatformInt64 requests;
@override final  PlatformInt64 bytes;
@override final  bool needsAsking;

/// Create a copy of MirrorCostInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$MirrorCostInfoCopyWith<_MirrorCostInfo> get copyWith => __$MirrorCostInfoCopyWithImpl<_MirrorCostInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _MirrorCostInfo&&(identical(other.requests, requests) || other.requests == requests)&&(identical(other.bytes, bytes) || other.bytes == bytes)&&(identical(other.needsAsking, needsAsking) || other.needsAsking == needsAsking));
}


@override
int get hashCode {
    return Object.hash(runtimeType,requests,bytes,needsAsking);
}

@override
String toString() {
    return 'MirrorCostInfo(requests: $requests, bytes: $bytes, needsAsking: $needsAsking)';
}


}

/// @nodoc
abstract mixin class _$MirrorCostInfoCopyWith<$Res> implements $MirrorCostInfoCopyWith<$Res> {
  factory _$MirrorCostInfoCopyWith(_MirrorCostInfo value, $Res Function(_MirrorCostInfo) _then) = __$MirrorCostInfoCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 requests, PlatformInt64 bytes, bool needsAsking
});




}
/// @nodoc
class __$MirrorCostInfoCopyWithImpl<$Res>
    implements _$MirrorCostInfoCopyWith<$Res> {
  __$MirrorCostInfoCopyWithImpl(this._self, this._then);

  final _MirrorCostInfo _self;
  final $Res Function(_MirrorCostInfo) _then;

/// Create a copy of MirrorCostInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? requests = null,Object? bytes = null,Object? needsAsking = null,}) {
  return _then(_MirrorCostInfo(
requests: null == requests ? _self.requests : requests // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,needsAsking: null == needsAsking ? _self.needsAsking : needsAsking // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$MirrorDestinationInfo {

 String get endpoint; String get region; String get bucket; String get prefix; String get accessKey; String get secretKey; int get packKb;
/// Create a copy of MirrorDestinationInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MirrorDestinationInfoCopyWith<MirrorDestinationInfo> get copyWith => _$MirrorDestinationInfoCopyWithImpl<MirrorDestinationInfo>(this as MirrorDestinationInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as MirrorDestinationInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MirrorDestinationInfo&&(identical(other.endpoint, _this.endpoint) || other.endpoint == _this.endpoint)&&(identical(other.region, _this.region) || other.region == _this.region)&&(identical(other.bucket, _this.bucket) || other.bucket == _this.bucket)&&(identical(other.prefix, _this.prefix) || other.prefix == _this.prefix)&&(identical(other.accessKey, _this.accessKey) || other.accessKey == _this.accessKey)&&(identical(other.secretKey, _this.secretKey) || other.secretKey == _this.secretKey)&&(identical(other.packKb, _this.packKb) || other.packKb == _this.packKb));
}


@override
int get hashCode {
  final _this = this as MirrorDestinationInfo;
  return Object.hash(runtimeType,_this.endpoint,_this.region,_this.bucket,_this.prefix,_this.accessKey,_this.secretKey,_this.packKb);
}

@override
String toString() {
  final _this = this as MirrorDestinationInfo;
  return 'MirrorDestinationInfo(endpoint: ${_this.endpoint}, region: ${_this.region}, bucket: ${_this.bucket}, prefix: ${_this.prefix}, accessKey: ${_this.accessKey}, secretKey: ${_this.secretKey}, packKb: ${_this.packKb})';
}


}

/// @nodoc
abstract mixin class $MirrorDestinationInfoCopyWith<$Res>  {
  factory $MirrorDestinationInfoCopyWith(MirrorDestinationInfo value, $Res Function(MirrorDestinationInfo) _then) = _$MirrorDestinationInfoCopyWithImpl;
@useResult
$Res call({
 String endpoint, String region, String bucket, String prefix, String accessKey, String secretKey, int packKb
});




}
/// @nodoc
class _$MirrorDestinationInfoCopyWithImpl<$Res>
    implements $MirrorDestinationInfoCopyWith<$Res> {
  _$MirrorDestinationInfoCopyWithImpl(this._self, this._then);

  final MirrorDestinationInfo _self;
  final $Res Function(MirrorDestinationInfo) _then;

/// Create a copy of MirrorDestinationInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? endpoint = null,Object? region = null,Object? bucket = null,Object? prefix = null,Object? accessKey = null,Object? secretKey = null,Object? packKb = null,}) {
  return _then(MirrorDestinationInfo(
endpoint: null == endpoint ? _self.endpoint : endpoint // ignore: cast_nullable_to_non_nullable
as String,region: null == region ? _self.region : region // ignore: cast_nullable_to_non_nullable
as String,bucket: null == bucket ? _self.bucket : bucket // ignore: cast_nullable_to_non_nullable
as String,prefix: null == prefix ? _self.prefix : prefix // ignore: cast_nullable_to_non_nullable
as String,accessKey: null == accessKey ? _self.accessKey : accessKey // ignore: cast_nullable_to_non_nullable
as String,secretKey: null == secretKey ? _self.secretKey : secretKey // ignore: cast_nullable_to_non_nullable
as String,packKb: null == packKb ? _self.packKb : packKb // ignore: cast_nullable_to_non_nullable
as int,
  ));
}

}


/// Adds pattern-matching-related methods to [MirrorDestinationInfo].
extension MirrorDestinationInfoPatterns on MirrorDestinationInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _MirrorDestinationInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _MirrorDestinationInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _MirrorDestinationInfo value)  $default,){
final _that = this;
switch (_that) {
case _MirrorDestinationInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _MirrorDestinationInfo value)?  $default,){
final _that = this;
switch (_that) {
case _MirrorDestinationInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String endpoint,  String region,  String bucket,  String prefix,  String accessKey,  String secretKey,  int packKb)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _MirrorDestinationInfo() when $default != null:
return $default(_that.endpoint,_that.region,_that.bucket,_that.prefix,_that.accessKey,_that.secretKey,_that.packKb);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String endpoint,  String region,  String bucket,  String prefix,  String accessKey,  String secretKey,  int packKb)  $default,) {final _that = this;
switch (_that) {
case _MirrorDestinationInfo():
return $default(_that.endpoint,_that.region,_that.bucket,_that.prefix,_that.accessKey,_that.secretKey,_that.packKb);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String endpoint,  String region,  String bucket,  String prefix,  String accessKey,  String secretKey,  int packKb)?  $default,) {final _that = this;
switch (_that) {
case _MirrorDestinationInfo() when $default != null:
return $default(_that.endpoint,_that.region,_that.bucket,_that.prefix,_that.accessKey,_that.secretKey,_that.packKb);case _:
  return null;

}
}

}

/// @nodoc


class _MirrorDestinationInfo implements MirrorDestinationInfo {
  const _MirrorDestinationInfo({required this.endpoint, required this.region, required this.bucket, required this.prefix, required this.accessKey, required this.secretKey, required this.packKb});
  

@override final  String endpoint;
@override final  String region;
@override final  String bucket;
@override final  String prefix;
@override final  String accessKey;
@override final  String secretKey;
@override final  int packKb;

/// Create a copy of MirrorDestinationInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$MirrorDestinationInfoCopyWith<_MirrorDestinationInfo> get copyWith => __$MirrorDestinationInfoCopyWithImpl<_MirrorDestinationInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _MirrorDestinationInfo&&(identical(other.endpoint, endpoint) || other.endpoint == endpoint)&&(identical(other.region, region) || other.region == region)&&(identical(other.bucket, bucket) || other.bucket == bucket)&&(identical(other.prefix, prefix) || other.prefix == prefix)&&(identical(other.accessKey, accessKey) || other.accessKey == accessKey)&&(identical(other.secretKey, secretKey) || other.secretKey == secretKey)&&(identical(other.packKb, packKb) || other.packKb == packKb));
}


@override
int get hashCode {
    return Object.hash(runtimeType,endpoint,region,bucket,prefix,accessKey,secretKey,packKb);
}

@override
String toString() {
    return 'MirrorDestinationInfo(endpoint: $endpoint, region: $region, bucket: $bucket, prefix: $prefix, accessKey: $accessKey, secretKey: $secretKey, packKb: $packKb)';
}


}

/// @nodoc
abstract mixin class _$MirrorDestinationInfoCopyWith<$Res> implements $MirrorDestinationInfoCopyWith<$Res> {
  factory _$MirrorDestinationInfoCopyWith(_MirrorDestinationInfo value, $Res Function(_MirrorDestinationInfo) _then) = __$MirrorDestinationInfoCopyWithImpl;
@override @useResult
$Res call({
 String endpoint, String region, String bucket, String prefix, String accessKey, String secretKey, int packKb
});




}
/// @nodoc
class __$MirrorDestinationInfoCopyWithImpl<$Res>
    implements _$MirrorDestinationInfoCopyWith<$Res> {
  __$MirrorDestinationInfoCopyWithImpl(this._self, this._then);

  final _MirrorDestinationInfo _self;
  final $Res Function(_MirrorDestinationInfo) _then;

/// Create a copy of MirrorDestinationInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? endpoint = null,Object? region = null,Object? bucket = null,Object? prefix = null,Object? accessKey = null,Object? secretKey = null,Object? packKb = null,}) {
  return _then(_MirrorDestinationInfo(
endpoint: null == endpoint ? _self.endpoint : endpoint // ignore: cast_nullable_to_non_nullable
as String,region: null == region ? _self.region : region // ignore: cast_nullable_to_non_nullable
as String,bucket: null == bucket ? _self.bucket : bucket // ignore: cast_nullable_to_non_nullable
as String,prefix: null == prefix ? _self.prefix : prefix // ignore: cast_nullable_to_non_nullable
as String,accessKey: null == accessKey ? _self.accessKey : accessKey // ignore: cast_nullable_to_non_nullable
as String,secretKey: null == secretKey ? _self.secretKey : secretKey // ignore: cast_nullable_to_non_nullable
as String,packKb: null == packKb ? _self.packKb : packKb // ignore: cast_nullable_to_non_nullable
as int,
  ));
}


}

/// @nodoc
mixin _$MirrorInfo {

 String get slot; MirrorDestinationInfo? get destination; String? get label; String get state; String? get note; MirrorLastInfo? get last; PlatformInt64? get sentBytes; MirrorBehindInfo? get behind; bool get checkingBehind; String? get behindNote; bool get running; bool get paused; bool get preparingToUpload; PlatformInt64? get indexingDone; PlatformInt64? get indexingTotal; PlatformInt64? get progressDone; PlatformInt64? get progressTotal; PlatformInt64? get mirroredCommitAt; String get itemName;
/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MirrorInfoCopyWith<MirrorInfo> get copyWith => _$MirrorInfoCopyWithImpl<MirrorInfo>(this as MirrorInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as MirrorInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MirrorInfo&&(identical(other.slot, _this.slot) || other.slot == _this.slot)&&(identical(other.destination, _this.destination) || other.destination == _this.destination)&&(identical(other.label, _this.label) || other.label == _this.label)&&(identical(other.state, _this.state) || other.state == _this.state)&&(identical(other.note, _this.note) || other.note == _this.note)&&(identical(other.last, _this.last) || other.last == _this.last)&&(identical(other.sentBytes, _this.sentBytes) || other.sentBytes == _this.sentBytes)&&(identical(other.behind, _this.behind) || other.behind == _this.behind)&&(identical(other.checkingBehind, _this.checkingBehind) || other.checkingBehind == _this.checkingBehind)&&(identical(other.behindNote, _this.behindNote) || other.behindNote == _this.behindNote)&&(identical(other.running, _this.running) || other.running == _this.running)&&(identical(other.paused, _this.paused) || other.paused == _this.paused)&&(identical(other.preparingToUpload, _this.preparingToUpload) || other.preparingToUpload == _this.preparingToUpload)&&(identical(other.indexingDone, _this.indexingDone) || other.indexingDone == _this.indexingDone)&&(identical(other.indexingTotal, _this.indexingTotal) || other.indexingTotal == _this.indexingTotal)&&(identical(other.progressDone, _this.progressDone) || other.progressDone == _this.progressDone)&&(identical(other.progressTotal, _this.progressTotal) || other.progressTotal == _this.progressTotal)&&(identical(other.mirroredCommitAt, _this.mirroredCommitAt) || other.mirroredCommitAt == _this.mirroredCommitAt)&&(identical(other.itemName, _this.itemName) || other.itemName == _this.itemName));
}


@override
int get hashCode {
  final _this = this as MirrorInfo;
  return Object.hashAll([runtimeType,_this.slot,_this.destination,_this.label,_this.state,_this.note,_this.last,_this.sentBytes,_this.behind,_this.checkingBehind,_this.behindNote,_this.running,_this.paused,_this.preparingToUpload,_this.indexingDone,_this.indexingTotal,_this.progressDone,_this.progressTotal,_this.mirroredCommitAt,_this.itemName]);
}

@override
String toString() {
  final _this = this as MirrorInfo;
  return 'MirrorInfo(slot: ${_this.slot}, destination: ${_this.destination}, label: ${_this.label}, state: ${_this.state}, note: ${_this.note}, last: ${_this.last}, sentBytes: ${_this.sentBytes}, behind: ${_this.behind}, checkingBehind: ${_this.checkingBehind}, behindNote: ${_this.behindNote}, running: ${_this.running}, paused: ${_this.paused}, preparingToUpload: ${_this.preparingToUpload}, indexingDone: ${_this.indexingDone}, indexingTotal: ${_this.indexingTotal}, progressDone: ${_this.progressDone}, progressTotal: ${_this.progressTotal}, mirroredCommitAt: ${_this.mirroredCommitAt}, itemName: ${_this.itemName})';
}


}

/// @nodoc
abstract mixin class $MirrorInfoCopyWith<$Res>  {
  factory $MirrorInfoCopyWith(MirrorInfo value, $Res Function(MirrorInfo) _then) = _$MirrorInfoCopyWithImpl;
@useResult
$Res call({
 String slot, MirrorDestinationInfo? destination, String? label, String state, String? note, MirrorLastInfo? last, PlatformInt64? sentBytes, MirrorBehindInfo? behind, bool checkingBehind, String? behindNote, bool running, bool paused, bool preparingToUpload, PlatformInt64? indexingDone, PlatformInt64? indexingTotal, PlatformInt64? progressDone, PlatformInt64? progressTotal, PlatformInt64? mirroredCommitAt, String itemName
});


$MirrorDestinationInfoCopyWith<$Res>? get destination;$MirrorLastInfoCopyWith<$Res>? get last;$MirrorBehindInfoCopyWith<$Res>? get behind;

}
/// @nodoc
class _$MirrorInfoCopyWithImpl<$Res>
    implements $MirrorInfoCopyWith<$Res> {
  _$MirrorInfoCopyWithImpl(this._self, this._then);

  final MirrorInfo _self;
  final $Res Function(MirrorInfo) _then;

/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? slot = null,Object? destination = freezed,Object? label = freezed,Object? state = null,Object? note = freezed,Object? last = freezed,Object? sentBytes = freezed,Object? behind = freezed,Object? checkingBehind = null,Object? behindNote = freezed,Object? running = null,Object? paused = null,Object? preparingToUpload = null,Object? indexingDone = freezed,Object? indexingTotal = freezed,Object? progressDone = freezed,Object? progressTotal = freezed,Object? mirroredCommitAt = freezed,Object? itemName = null,}) {
  return _then(MirrorInfo(
slot: null == slot ? _self.slot : slot // ignore: cast_nullable_to_non_nullable
as String,destination: freezed == destination ? _self.destination : destination // ignore: cast_nullable_to_non_nullable
as MirrorDestinationInfo?,label: freezed == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String?,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as String,note: freezed == note ? _self.note : note // ignore: cast_nullable_to_non_nullable
as String?,last: freezed == last ? _self.last : last // ignore: cast_nullable_to_non_nullable
as MirrorLastInfo?,sentBytes: freezed == sentBytes ? _self.sentBytes : sentBytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,behind: freezed == behind ? _self.behind : behind // ignore: cast_nullable_to_non_nullable
as MirrorBehindInfo?,checkingBehind: null == checkingBehind ? _self.checkingBehind : checkingBehind // ignore: cast_nullable_to_non_nullable
as bool,behindNote: freezed == behindNote ? _self.behindNote : behindNote // ignore: cast_nullable_to_non_nullable
as String?,running: null == running ? _self.running : running // ignore: cast_nullable_to_non_nullable
as bool,paused: null == paused ? _self.paused : paused // ignore: cast_nullable_to_non_nullable
as bool,preparingToUpload: null == preparingToUpload ? _self.preparingToUpload : preparingToUpload // ignore: cast_nullable_to_non_nullable
as bool,indexingDone: freezed == indexingDone ? _self.indexingDone : indexingDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,indexingTotal: freezed == indexingTotal ? _self.indexingTotal : indexingTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressDone: freezed == progressDone ? _self.progressDone : progressDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressTotal: freezed == progressTotal ? _self.progressTotal : progressTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,mirroredCommitAt: freezed == mirroredCommitAt ? _self.mirroredCommitAt : mirroredCommitAt // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,itemName: null == itemName ? _self.itemName : itemName // ignore: cast_nullable_to_non_nullable
as String,
  ));
}
/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$MirrorDestinationInfoCopyWith<$Res>? get destination {
    if (_self.destination == null) {
    return null;
  }

  return $MirrorDestinationInfoCopyWith<$Res>(_self.destination!, (value) {
    return _then(_self.copyWith(destination: value));
  });
}/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$MirrorLastInfoCopyWith<$Res>? get last {
    if (_self.last == null) {
    return null;
  }

  return $MirrorLastInfoCopyWith<$Res>(_self.last!, (value) {
    return _then(_self.copyWith(last: value));
  });
}/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$MirrorBehindInfoCopyWith<$Res>? get behind {
    if (_self.behind == null) {
    return null;
  }

  return $MirrorBehindInfoCopyWith<$Res>(_self.behind!, (value) {
    return _then(_self.copyWith(behind: value));
  });
}
}


/// Adds pattern-matching-related methods to [MirrorInfo].
extension MirrorInfoPatterns on MirrorInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _MirrorInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _MirrorInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _MirrorInfo value)  $default,){
final _that = this;
switch (_that) {
case _MirrorInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _MirrorInfo value)?  $default,){
final _that = this;
switch (_that) {
case _MirrorInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String slot,  MirrorDestinationInfo? destination,  String? label,  String state,  String? note,  MirrorLastInfo? last,  PlatformInt64? sentBytes,  MirrorBehindInfo? behind,  bool checkingBehind,  String? behindNote,  bool running,  bool paused,  bool preparingToUpload,  PlatformInt64? indexingDone,  PlatformInt64? indexingTotal,  PlatformInt64? progressDone,  PlatformInt64? progressTotal,  PlatformInt64? mirroredCommitAt,  String itemName)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _MirrorInfo() when $default != null:
return $default(_that.slot,_that.destination,_that.label,_that.state,_that.note,_that.last,_that.sentBytes,_that.behind,_that.checkingBehind,_that.behindNote,_that.running,_that.paused,_that.preparingToUpload,_that.indexingDone,_that.indexingTotal,_that.progressDone,_that.progressTotal,_that.mirroredCommitAt,_that.itemName);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String slot,  MirrorDestinationInfo? destination,  String? label,  String state,  String? note,  MirrorLastInfo? last,  PlatformInt64? sentBytes,  MirrorBehindInfo? behind,  bool checkingBehind,  String? behindNote,  bool running,  bool paused,  bool preparingToUpload,  PlatformInt64? indexingDone,  PlatformInt64? indexingTotal,  PlatformInt64? progressDone,  PlatformInt64? progressTotal,  PlatformInt64? mirroredCommitAt,  String itemName)  $default,) {final _that = this;
switch (_that) {
case _MirrorInfo():
return $default(_that.slot,_that.destination,_that.label,_that.state,_that.note,_that.last,_that.sentBytes,_that.behind,_that.checkingBehind,_that.behindNote,_that.running,_that.paused,_that.preparingToUpload,_that.indexingDone,_that.indexingTotal,_that.progressDone,_that.progressTotal,_that.mirroredCommitAt,_that.itemName);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String slot,  MirrorDestinationInfo? destination,  String? label,  String state,  String? note,  MirrorLastInfo? last,  PlatformInt64? sentBytes,  MirrorBehindInfo? behind,  bool checkingBehind,  String? behindNote,  bool running,  bool paused,  bool preparingToUpload,  PlatformInt64? indexingDone,  PlatformInt64? indexingTotal,  PlatformInt64? progressDone,  PlatformInt64? progressTotal,  PlatformInt64? mirroredCommitAt,  String itemName)?  $default,) {final _that = this;
switch (_that) {
case _MirrorInfo() when $default != null:
return $default(_that.slot,_that.destination,_that.label,_that.state,_that.note,_that.last,_that.sentBytes,_that.behind,_that.checkingBehind,_that.behindNote,_that.running,_that.paused,_that.preparingToUpload,_that.indexingDone,_that.indexingTotal,_that.progressDone,_that.progressTotal,_that.mirroredCommitAt,_that.itemName);case _:
  return null;

}
}

}

/// @nodoc


class _MirrorInfo implements MirrorInfo {
  const _MirrorInfo({required this.slot, this.destination, this.label, required this.state, this.note, this.last, this.sentBytes, this.behind, required this.checkingBehind, this.behindNote, required this.running, required this.paused, required this.preparingToUpload, this.indexingDone, this.indexingTotal, this.progressDone, this.progressTotal, this.mirroredCommitAt, required this.itemName});
  

@override final  String slot;
@override final  MirrorDestinationInfo? destination;
@override final  String? label;
@override final  String state;
@override final  String? note;
@override final  MirrorLastInfo? last;
@override final  PlatformInt64? sentBytes;
@override final  MirrorBehindInfo? behind;
@override final  bool checkingBehind;
@override final  String? behindNote;
@override final  bool running;
@override final  bool paused;
@override final  bool preparingToUpload;
@override final  PlatformInt64? indexingDone;
@override final  PlatformInt64? indexingTotal;
@override final  PlatformInt64? progressDone;
@override final  PlatformInt64? progressTotal;
@override final  PlatformInt64? mirroredCommitAt;
@override final  String itemName;

/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$MirrorInfoCopyWith<_MirrorInfo> get copyWith => __$MirrorInfoCopyWithImpl<_MirrorInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _MirrorInfo&&(identical(other.slot, slot) || other.slot == slot)&&(identical(other.destination, destination) || other.destination == destination)&&(identical(other.label, label) || other.label == label)&&(identical(other.state, state) || other.state == state)&&(identical(other.note, note) || other.note == note)&&(identical(other.last, last) || other.last == last)&&(identical(other.sentBytes, sentBytes) || other.sentBytes == sentBytes)&&(identical(other.behind, behind) || other.behind == behind)&&(identical(other.checkingBehind, checkingBehind) || other.checkingBehind == checkingBehind)&&(identical(other.behindNote, behindNote) || other.behindNote == behindNote)&&(identical(other.running, running) || other.running == running)&&(identical(other.paused, paused) || other.paused == paused)&&(identical(other.preparingToUpload, preparingToUpload) || other.preparingToUpload == preparingToUpload)&&(identical(other.indexingDone, indexingDone) || other.indexingDone == indexingDone)&&(identical(other.indexingTotal, indexingTotal) || other.indexingTotal == indexingTotal)&&(identical(other.progressDone, progressDone) || other.progressDone == progressDone)&&(identical(other.progressTotal, progressTotal) || other.progressTotal == progressTotal)&&(identical(other.mirroredCommitAt, mirroredCommitAt) || other.mirroredCommitAt == mirroredCommitAt)&&(identical(other.itemName, itemName) || other.itemName == itemName));
}


@override
int get hashCode {
    return Object.hashAll([runtimeType,slot,destination,label,state,note,last,sentBytes,behind,checkingBehind,behindNote,running,paused,preparingToUpload,indexingDone,indexingTotal,progressDone,progressTotal,mirroredCommitAt,itemName]);
}

@override
String toString() {
    return 'MirrorInfo(slot: $slot, destination: $destination, label: $label, state: $state, note: $note, last: $last, sentBytes: $sentBytes, behind: $behind, checkingBehind: $checkingBehind, behindNote: $behindNote, running: $running, paused: $paused, preparingToUpload: $preparingToUpload, indexingDone: $indexingDone, indexingTotal: $indexingTotal, progressDone: $progressDone, progressTotal: $progressTotal, mirroredCommitAt: $mirroredCommitAt, itemName: $itemName)';
}


}

/// @nodoc
abstract mixin class _$MirrorInfoCopyWith<$Res> implements $MirrorInfoCopyWith<$Res> {
  factory _$MirrorInfoCopyWith(_MirrorInfo value, $Res Function(_MirrorInfo) _then) = __$MirrorInfoCopyWithImpl;
@override @useResult
$Res call({
 String slot, MirrorDestinationInfo? destination, String? label, String state, String? note, MirrorLastInfo? last, PlatformInt64? sentBytes, MirrorBehindInfo? behind, bool checkingBehind, String? behindNote, bool running, bool paused, bool preparingToUpload, PlatformInt64? indexingDone, PlatformInt64? indexingTotal, PlatformInt64? progressDone, PlatformInt64? progressTotal, PlatformInt64? mirroredCommitAt, String itemName
});


@override $MirrorDestinationInfoCopyWith<$Res>? get destination;@override $MirrorLastInfoCopyWith<$Res>? get last;@override $MirrorBehindInfoCopyWith<$Res>? get behind;

}
/// @nodoc
class __$MirrorInfoCopyWithImpl<$Res>
    implements _$MirrorInfoCopyWith<$Res> {
  __$MirrorInfoCopyWithImpl(this._self, this._then);

  final _MirrorInfo _self;
  final $Res Function(_MirrorInfo) _then;

/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? slot = null,Object? destination = freezed,Object? label = freezed,Object? state = null,Object? note = freezed,Object? last = freezed,Object? sentBytes = freezed,Object? behind = freezed,Object? checkingBehind = null,Object? behindNote = freezed,Object? running = null,Object? paused = null,Object? preparingToUpload = null,Object? indexingDone = freezed,Object? indexingTotal = freezed,Object? progressDone = freezed,Object? progressTotal = freezed,Object? mirroredCommitAt = freezed,Object? itemName = null,}) {
  return _then(_MirrorInfo(
slot: null == slot ? _self.slot : slot // ignore: cast_nullable_to_non_nullable
as String,destination: freezed == destination ? _self.destination : destination // ignore: cast_nullable_to_non_nullable
as MirrorDestinationInfo?,label: freezed == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String?,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as String,note: freezed == note ? _self.note : note // ignore: cast_nullable_to_non_nullable
as String?,last: freezed == last ? _self.last : last // ignore: cast_nullable_to_non_nullable
as MirrorLastInfo?,sentBytes: freezed == sentBytes ? _self.sentBytes : sentBytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,behind: freezed == behind ? _self.behind : behind // ignore: cast_nullable_to_non_nullable
as MirrorBehindInfo?,checkingBehind: null == checkingBehind ? _self.checkingBehind : checkingBehind // ignore: cast_nullable_to_non_nullable
as bool,behindNote: freezed == behindNote ? _self.behindNote : behindNote // ignore: cast_nullable_to_non_nullable
as String?,running: null == running ? _self.running : running // ignore: cast_nullable_to_non_nullable
as bool,paused: null == paused ? _self.paused : paused // ignore: cast_nullable_to_non_nullable
as bool,preparingToUpload: null == preparingToUpload ? _self.preparingToUpload : preparingToUpload // ignore: cast_nullable_to_non_nullable
as bool,indexingDone: freezed == indexingDone ? _self.indexingDone : indexingDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,indexingTotal: freezed == indexingTotal ? _self.indexingTotal : indexingTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressDone: freezed == progressDone ? _self.progressDone : progressDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressTotal: freezed == progressTotal ? _self.progressTotal : progressTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,mirroredCommitAt: freezed == mirroredCommitAt ? _self.mirroredCommitAt : mirroredCommitAt // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,itemName: null == itemName ? _self.itemName : itemName // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$MirrorDestinationInfoCopyWith<$Res>? get destination {
    if (_self.destination == null) {
    return null;
  }

  return $MirrorDestinationInfoCopyWith<$Res>(_self.destination!, (value) {
    return _then(_self.copyWith(destination: value));
  });
}/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$MirrorLastInfoCopyWith<$Res>? get last {
    if (_self.last == null) {
    return null;
  }

  return $MirrorLastInfoCopyWith<$Res>(_self.last!, (value) {
    return _then(_self.copyWith(last: value));
  });
}/// Create a copy of MirrorInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$MirrorBehindInfoCopyWith<$Res>? get behind {
    if (_self.behind == null) {
    return null;
  }

  return $MirrorBehindInfoCopyWith<$Res>(_self.behind!, (value) {
    return _then(_self.copyWith(behind: value));
  });
}
}

/// @nodoc
mixin _$MirrorLastInfo {

 PlatformInt64 get at; PlatformInt64 get head; PlatformInt64 get blobs; PlatformInt64 get bytes; PlatformInt64 get verified; PlatformInt64 get unverified;
/// Create a copy of MirrorLastInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MirrorLastInfoCopyWith<MirrorLastInfo> get copyWith => _$MirrorLastInfoCopyWithImpl<MirrorLastInfo>(this as MirrorLastInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as MirrorLastInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MirrorLastInfo&&(identical(other.at, _this.at) || other.at == _this.at)&&(identical(other.head, _this.head) || other.head == _this.head)&&(identical(other.blobs, _this.blobs) || other.blobs == _this.blobs)&&(identical(other.bytes, _this.bytes) || other.bytes == _this.bytes)&&(identical(other.verified, _this.verified) || other.verified == _this.verified)&&(identical(other.unverified, _this.unverified) || other.unverified == _this.unverified));
}


@override
int get hashCode {
  final _this = this as MirrorLastInfo;
  return Object.hash(runtimeType,_this.at,_this.head,_this.blobs,_this.bytes,_this.verified,_this.unverified);
}

@override
String toString() {
  final _this = this as MirrorLastInfo;
  return 'MirrorLastInfo(at: ${_this.at}, head: ${_this.head}, blobs: ${_this.blobs}, bytes: ${_this.bytes}, verified: ${_this.verified}, unverified: ${_this.unverified})';
}


}

/// @nodoc
abstract mixin class $MirrorLastInfoCopyWith<$Res>  {
  factory $MirrorLastInfoCopyWith(MirrorLastInfo value, $Res Function(MirrorLastInfo) _then) = _$MirrorLastInfoCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 at, PlatformInt64 head, PlatformInt64 blobs, PlatformInt64 bytes, PlatformInt64 verified, PlatformInt64 unverified
});




}
/// @nodoc
class _$MirrorLastInfoCopyWithImpl<$Res>
    implements $MirrorLastInfoCopyWith<$Res> {
  _$MirrorLastInfoCopyWithImpl(this._self, this._then);

  final MirrorLastInfo _self;
  final $Res Function(MirrorLastInfo) _then;

/// Create a copy of MirrorLastInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? at = null,Object? head = null,Object? blobs = null,Object? bytes = null,Object? verified = null,Object? unverified = null,}) {
  return _then(MirrorLastInfo(
at: null == at ? _self.at : at // ignore: cast_nullable_to_non_nullable
as PlatformInt64,head: null == head ? _self.head : head // ignore: cast_nullable_to_non_nullable
as PlatformInt64,blobs: null == blobs ? _self.blobs : blobs // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,verified: null == verified ? _self.verified : verified // ignore: cast_nullable_to_non_nullable
as PlatformInt64,unverified: null == unverified ? _self.unverified : unverified // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [MirrorLastInfo].
extension MirrorLastInfoPatterns on MirrorLastInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _MirrorLastInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _MirrorLastInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _MirrorLastInfo value)  $default,){
final _that = this;
switch (_that) {
case _MirrorLastInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _MirrorLastInfo value)?  $default,){
final _that = this;
switch (_that) {
case _MirrorLastInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 at,  PlatformInt64 head,  PlatformInt64 blobs,  PlatformInt64 bytes,  PlatformInt64 verified,  PlatformInt64 unverified)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _MirrorLastInfo() when $default != null:
return $default(_that.at,_that.head,_that.blobs,_that.bytes,_that.verified,_that.unverified);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 at,  PlatformInt64 head,  PlatformInt64 blobs,  PlatformInt64 bytes,  PlatformInt64 verified,  PlatformInt64 unverified)  $default,) {final _that = this;
switch (_that) {
case _MirrorLastInfo():
return $default(_that.at,_that.head,_that.blobs,_that.bytes,_that.verified,_that.unverified);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 at,  PlatformInt64 head,  PlatformInt64 blobs,  PlatformInt64 bytes,  PlatformInt64 verified,  PlatformInt64 unverified)?  $default,) {final _that = this;
switch (_that) {
case _MirrorLastInfo() when $default != null:
return $default(_that.at,_that.head,_that.blobs,_that.bytes,_that.verified,_that.unverified);case _:
  return null;

}
}

}

/// @nodoc


class _MirrorLastInfo implements MirrorLastInfo {
  const _MirrorLastInfo({required this.at, required this.head, required this.blobs, required this.bytes, required this.verified, required this.unverified});
  

@override final  PlatformInt64 at;
@override final  PlatformInt64 head;
@override final  PlatformInt64 blobs;
@override final  PlatformInt64 bytes;
@override final  PlatformInt64 verified;
@override final  PlatformInt64 unverified;

/// Create a copy of MirrorLastInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$MirrorLastInfoCopyWith<_MirrorLastInfo> get copyWith => __$MirrorLastInfoCopyWithImpl<_MirrorLastInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _MirrorLastInfo&&(identical(other.at, at) || other.at == at)&&(identical(other.head, head) || other.head == head)&&(identical(other.blobs, blobs) || other.blobs == blobs)&&(identical(other.bytes, bytes) || other.bytes == bytes)&&(identical(other.verified, verified) || other.verified == verified)&&(identical(other.unverified, unverified) || other.unverified == unverified));
}


@override
int get hashCode {
    return Object.hash(runtimeType,at,head,blobs,bytes,verified,unverified);
}

@override
String toString() {
    return 'MirrorLastInfo(at: $at, head: $head, blobs: $blobs, bytes: $bytes, verified: $verified, unverified: $unverified)';
}


}

/// @nodoc
abstract mixin class _$MirrorLastInfoCopyWith<$Res> implements $MirrorLastInfoCopyWith<$Res> {
  factory _$MirrorLastInfoCopyWith(_MirrorLastInfo value, $Res Function(_MirrorLastInfo) _then) = __$MirrorLastInfoCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 at, PlatformInt64 head, PlatformInt64 blobs, PlatformInt64 bytes, PlatformInt64 verified, PlatformInt64 unverified
});




}
/// @nodoc
class __$MirrorLastInfoCopyWithImpl<$Res>
    implements _$MirrorLastInfoCopyWith<$Res> {
  __$MirrorLastInfoCopyWithImpl(this._self, this._then);

  final _MirrorLastInfo _self;
  final $Res Function(_MirrorLastInfo) _then;

/// Create a copy of MirrorLastInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? at = null,Object? head = null,Object? blobs = null,Object? bytes = null,Object? verified = null,Object? unverified = null,}) {
  return _then(_MirrorLastInfo(
at: null == at ? _self.at : at // ignore: cast_nullable_to_non_nullable
as PlatformInt64,head: null == head ? _self.head : head // ignore: cast_nullable_to_non_nullable
as PlatformInt64,blobs: null == blobs ? _self.blobs : blobs // ignore: cast_nullable_to_non_nullable
as PlatformInt64,bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,verified: null == verified ? _self.verified : verified // ignore: cast_nullable_to_non_nullable
as PlatformInt64,unverified: null == unverified ? _self.unverified : unverified // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$MonthInfo {

 String get title; PlatformInt64 get start; PlatformInt64 get len;
/// Create a copy of MonthInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MonthInfoCopyWith<MonthInfo> get copyWith => _$MonthInfoCopyWithImpl<MonthInfo>(this as MonthInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as MonthInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MonthInfo&&(identical(other.title, _this.title) || other.title == _this.title)&&(identical(other.start, _this.start) || other.start == _this.start)&&(identical(other.len, _this.len) || other.len == _this.len));
}


@override
int get hashCode {
  final _this = this as MonthInfo;
  return Object.hash(runtimeType,_this.title,_this.start,_this.len);
}

@override
String toString() {
  final _this = this as MonthInfo;
  return 'MonthInfo(title: ${_this.title}, start: ${_this.start}, len: ${_this.len})';
}


}

/// @nodoc
abstract mixin class $MonthInfoCopyWith<$Res>  {
  factory $MonthInfoCopyWith(MonthInfo value, $Res Function(MonthInfo) _then) = _$MonthInfoCopyWithImpl;
@useResult
$Res call({
 String title, PlatformInt64 start, PlatformInt64 len
});




}
/// @nodoc
class _$MonthInfoCopyWithImpl<$Res>
    implements $MonthInfoCopyWith<$Res> {
  _$MonthInfoCopyWithImpl(this._self, this._then);

  final MonthInfo _self;
  final $Res Function(MonthInfo) _then;

/// Create a copy of MonthInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? title = null,Object? start = null,Object? len = null,}) {
  return _then(MonthInfo(
title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,start: null == start ? _self.start : start // ignore: cast_nullable_to_non_nullable
as PlatformInt64,len: null == len ? _self.len : len // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [MonthInfo].
extension MonthInfoPatterns on MonthInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _MonthInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _MonthInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _MonthInfo value)  $default,){
final _that = this;
switch (_that) {
case _MonthInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _MonthInfo value)?  $default,){
final _that = this;
switch (_that) {
case _MonthInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String title,  PlatformInt64 start,  PlatformInt64 len)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _MonthInfo() when $default != null:
return $default(_that.title,_that.start,_that.len);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String title,  PlatformInt64 start,  PlatformInt64 len)  $default,) {final _that = this;
switch (_that) {
case _MonthInfo():
return $default(_that.title,_that.start,_that.len);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String title,  PlatformInt64 start,  PlatformInt64 len)?  $default,) {final _that = this;
switch (_that) {
case _MonthInfo() when $default != null:
return $default(_that.title,_that.start,_that.len);case _:
  return null;

}
}

}

/// @nodoc


class _MonthInfo implements MonthInfo {
  const _MonthInfo({required this.title, required this.start, required this.len});
  

@override final  String title;
@override final  PlatformInt64 start;
@override final  PlatformInt64 len;

/// Create a copy of MonthInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$MonthInfoCopyWith<_MonthInfo> get copyWith => __$MonthInfoCopyWithImpl<_MonthInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _MonthInfo&&(identical(other.title, title) || other.title == title)&&(identical(other.start, start) || other.start == start)&&(identical(other.len, len) || other.len == len));
}


@override
int get hashCode {
    return Object.hash(runtimeType,title,start,len);
}

@override
String toString() {
    return 'MonthInfo(title: $title, start: $start, len: $len)';
}


}

/// @nodoc
abstract mixin class _$MonthInfoCopyWith<$Res> implements $MonthInfoCopyWith<$Res> {
  factory _$MonthInfoCopyWith(_MonthInfo value, $Res Function(_MonthInfo) _then) = __$MonthInfoCopyWithImpl;
@override @useResult
$Res call({
 String title, PlatformInt64 start, PlatformInt64 len
});




}
/// @nodoc
class __$MonthInfoCopyWithImpl<$Res>
    implements _$MonthInfoCopyWith<$Res> {
  __$MonthInfoCopyWithImpl(this._self, this._then);

  final _MonthInfo _self;
  final $Res Function(_MonthInfo) _then;

/// Create a copy of MonthInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? title = null,Object? start = null,Object? len = null,}) {
  return _then(_MonthInfo(
title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,start: null == start ? _self.start : start // ignore: cast_nullable_to_non_nullable
as PlatformInt64,len: null == len ? _self.len : len // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$NativeThumbnailInfo {

 String? get captured; double? get duration; double? get latitude; double? get longitude; String? get iso6709;
/// Create a copy of NativeThumbnailInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$NativeThumbnailInfoCopyWith<NativeThumbnailInfo> get copyWith => _$NativeThumbnailInfoCopyWithImpl<NativeThumbnailInfo>(this as NativeThumbnailInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as NativeThumbnailInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is NativeThumbnailInfo&&(identical(other.captured, _this.captured) || other.captured == _this.captured)&&(identical(other.duration, _this.duration) || other.duration == _this.duration)&&(identical(other.latitude, _this.latitude) || other.latitude == _this.latitude)&&(identical(other.longitude, _this.longitude) || other.longitude == _this.longitude)&&(identical(other.iso6709, _this.iso6709) || other.iso6709 == _this.iso6709));
}


@override
int get hashCode {
  final _this = this as NativeThumbnailInfo;
  return Object.hash(runtimeType,_this.captured,_this.duration,_this.latitude,_this.longitude,_this.iso6709);
}

@override
String toString() {
  final _this = this as NativeThumbnailInfo;
  return 'NativeThumbnailInfo(captured: ${_this.captured}, duration: ${_this.duration}, latitude: ${_this.latitude}, longitude: ${_this.longitude}, iso6709: ${_this.iso6709})';
}


}

/// @nodoc
abstract mixin class $NativeThumbnailInfoCopyWith<$Res>  {
  factory $NativeThumbnailInfoCopyWith(NativeThumbnailInfo value, $Res Function(NativeThumbnailInfo) _then) = _$NativeThumbnailInfoCopyWithImpl;
@useResult
$Res call({
 String? captured, double? duration, double? latitude, double? longitude, String? iso6709
});




}
/// @nodoc
class _$NativeThumbnailInfoCopyWithImpl<$Res>
    implements $NativeThumbnailInfoCopyWith<$Res> {
  _$NativeThumbnailInfoCopyWithImpl(this._self, this._then);

  final NativeThumbnailInfo _self;
  final $Res Function(NativeThumbnailInfo) _then;

/// Create a copy of NativeThumbnailInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? captured = freezed,Object? duration = freezed,Object? latitude = freezed,Object? longitude = freezed,Object? iso6709 = freezed,}) {
  return _then(NativeThumbnailInfo(
captured: freezed == captured ? _self.captured : captured // ignore: cast_nullable_to_non_nullable
as String?,duration: freezed == duration ? _self.duration : duration // ignore: cast_nullable_to_non_nullable
as double?,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,iso6709: freezed == iso6709 ? _self.iso6709 : iso6709 // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [NativeThumbnailInfo].
extension NativeThumbnailInfoPatterns on NativeThumbnailInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _NativeThumbnailInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _NativeThumbnailInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _NativeThumbnailInfo value)  $default,){
final _that = this;
switch (_that) {
case _NativeThumbnailInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _NativeThumbnailInfo value)?  $default,){
final _that = this;
switch (_that) {
case _NativeThumbnailInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String? captured,  double? duration,  double? latitude,  double? longitude,  String? iso6709)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _NativeThumbnailInfo() when $default != null:
return $default(_that.captured,_that.duration,_that.latitude,_that.longitude,_that.iso6709);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String? captured,  double? duration,  double? latitude,  double? longitude,  String? iso6709)  $default,) {final _that = this;
switch (_that) {
case _NativeThumbnailInfo():
return $default(_that.captured,_that.duration,_that.latitude,_that.longitude,_that.iso6709);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String? captured,  double? duration,  double? latitude,  double? longitude,  String? iso6709)?  $default,) {final _that = this;
switch (_that) {
case _NativeThumbnailInfo() when $default != null:
return $default(_that.captured,_that.duration,_that.latitude,_that.longitude,_that.iso6709);case _:
  return null;

}
}

}

/// @nodoc


class _NativeThumbnailInfo implements NativeThumbnailInfo {
  const _NativeThumbnailInfo({this.captured, this.duration, this.latitude, this.longitude, this.iso6709});
  

@override final  String? captured;
@override final  double? duration;
@override final  double? latitude;
@override final  double? longitude;
@override final  String? iso6709;

/// Create a copy of NativeThumbnailInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$NativeThumbnailInfoCopyWith<_NativeThumbnailInfo> get copyWith => __$NativeThumbnailInfoCopyWithImpl<_NativeThumbnailInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _NativeThumbnailInfo&&(identical(other.captured, captured) || other.captured == captured)&&(identical(other.duration, duration) || other.duration == duration)&&(identical(other.latitude, latitude) || other.latitude == latitude)&&(identical(other.longitude, longitude) || other.longitude == longitude)&&(identical(other.iso6709, iso6709) || other.iso6709 == iso6709));
}


@override
int get hashCode {
    return Object.hash(runtimeType,captured,duration,latitude,longitude,iso6709);
}

@override
String toString() {
    return 'NativeThumbnailInfo(captured: $captured, duration: $duration, latitude: $latitude, longitude: $longitude, iso6709: $iso6709)';
}


}

/// @nodoc
abstract mixin class _$NativeThumbnailInfoCopyWith<$Res> implements $NativeThumbnailInfoCopyWith<$Res> {
  factory _$NativeThumbnailInfoCopyWith(_NativeThumbnailInfo value, $Res Function(_NativeThumbnailInfo) _then) = __$NativeThumbnailInfoCopyWithImpl;
@override @useResult
$Res call({
 String? captured, double? duration, double? latitude, double? longitude, String? iso6709
});




}
/// @nodoc
class __$NativeThumbnailInfoCopyWithImpl<$Res>
    implements _$NativeThumbnailInfoCopyWith<$Res> {
  __$NativeThumbnailInfoCopyWithImpl(this._self, this._then);

  final _NativeThumbnailInfo _self;
  final $Res Function(_NativeThumbnailInfo) _then;

/// Create a copy of NativeThumbnailInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? captured = freezed,Object? duration = freezed,Object? latitude = freezed,Object? longitude = freezed,Object? iso6709 = freezed,}) {
  return _then(_NativeThumbnailInfo(
captured: freezed == captured ? _self.captured : captured // ignore: cast_nullable_to_non_nullable
as String?,duration: freezed == duration ? _self.duration : duration // ignore: cast_nullable_to_non_nullable
as double?,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,iso6709: freezed == iso6709 ? _self.iso6709 : iso6709 // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$NewShareInfo {

 ShareTargetInfo get target; String get title; bool get live; bool get allowContributions; PlatformInt64? get expiresMs; String? get passcode;
/// Create a copy of NewShareInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$NewShareInfoCopyWith<NewShareInfo> get copyWith => _$NewShareInfoCopyWithImpl<NewShareInfo>(this as NewShareInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as NewShareInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is NewShareInfo&&(identical(other.target, _this.target) || other.target == _this.target)&&(identical(other.title, _this.title) || other.title == _this.title)&&(identical(other.live, _this.live) || other.live == _this.live)&&(identical(other.allowContributions, _this.allowContributions) || other.allowContributions == _this.allowContributions)&&(identical(other.expiresMs, _this.expiresMs) || other.expiresMs == _this.expiresMs)&&(identical(other.passcode, _this.passcode) || other.passcode == _this.passcode));
}


@override
int get hashCode {
  final _this = this as NewShareInfo;
  return Object.hash(runtimeType,_this.target,_this.title,_this.live,_this.allowContributions,_this.expiresMs,_this.passcode);
}

@override
String toString() {
  final _this = this as NewShareInfo;
  return 'NewShareInfo(target: ${_this.target}, title: ${_this.title}, live: ${_this.live}, allowContributions: ${_this.allowContributions}, expiresMs: ${_this.expiresMs}, passcode: ${_this.passcode})';
}


}

/// @nodoc
abstract mixin class $NewShareInfoCopyWith<$Res>  {
  factory $NewShareInfoCopyWith(NewShareInfo value, $Res Function(NewShareInfo) _then) = _$NewShareInfoCopyWithImpl;
@useResult
$Res call({
 ShareTargetInfo target, String title, bool live, bool allowContributions, PlatformInt64? expiresMs, String? passcode
});


$ShareTargetInfoCopyWith<$Res> get target;

}
/// @nodoc
class _$NewShareInfoCopyWithImpl<$Res>
    implements $NewShareInfoCopyWith<$Res> {
  _$NewShareInfoCopyWithImpl(this._self, this._then);

  final NewShareInfo _self;
  final $Res Function(NewShareInfo) _then;

/// Create a copy of NewShareInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? target = null,Object? title = null,Object? live = null,Object? allowContributions = null,Object? expiresMs = freezed,Object? passcode = freezed,}) {
  return _then(NewShareInfo(
target: null == target ? _self.target : target // ignore: cast_nullable_to_non_nullable
as ShareTargetInfo,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,live: null == live ? _self.live : live // ignore: cast_nullable_to_non_nullable
as bool,allowContributions: null == allowContributions ? _self.allowContributions : allowContributions // ignore: cast_nullable_to_non_nullable
as bool,expiresMs: freezed == expiresMs ? _self.expiresMs : expiresMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,passcode: freezed == passcode ? _self.passcode : passcode // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}
/// Create a copy of NewShareInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$ShareTargetInfoCopyWith<$Res> get target {
  
  return $ShareTargetInfoCopyWith<$Res>(_self.target, (value) {
    return _then(_self.copyWith(target: value));
  });
}
}


/// Adds pattern-matching-related methods to [NewShareInfo].
extension NewShareInfoPatterns on NewShareInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _NewShareInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _NewShareInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _NewShareInfo value)  $default,){
final _that = this;
switch (_that) {
case _NewShareInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _NewShareInfo value)?  $default,){
final _that = this;
switch (_that) {
case _NewShareInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( ShareTargetInfo target,  String title,  bool live,  bool allowContributions,  PlatformInt64? expiresMs,  String? passcode)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _NewShareInfo() when $default != null:
return $default(_that.target,_that.title,_that.live,_that.allowContributions,_that.expiresMs,_that.passcode);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( ShareTargetInfo target,  String title,  bool live,  bool allowContributions,  PlatformInt64? expiresMs,  String? passcode)  $default,) {final _that = this;
switch (_that) {
case _NewShareInfo():
return $default(_that.target,_that.title,_that.live,_that.allowContributions,_that.expiresMs,_that.passcode);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( ShareTargetInfo target,  String title,  bool live,  bool allowContributions,  PlatformInt64? expiresMs,  String? passcode)?  $default,) {final _that = this;
switch (_that) {
case _NewShareInfo() when $default != null:
return $default(_that.target,_that.title,_that.live,_that.allowContributions,_that.expiresMs,_that.passcode);case _:
  return null;

}
}

}

/// @nodoc


class _NewShareInfo implements NewShareInfo {
  const _NewShareInfo({required this.target, required this.title, required this.live, required this.allowContributions, this.expiresMs, this.passcode});
  

@override final  ShareTargetInfo target;
@override final  String title;
@override final  bool live;
@override final  bool allowContributions;
@override final  PlatformInt64? expiresMs;
@override final  String? passcode;

/// Create a copy of NewShareInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$NewShareInfoCopyWith<_NewShareInfo> get copyWith => __$NewShareInfoCopyWithImpl<_NewShareInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _NewShareInfo&&(identical(other.target, target) || other.target == target)&&(identical(other.title, title) || other.title == title)&&(identical(other.live, live) || other.live == live)&&(identical(other.allowContributions, allowContributions) || other.allowContributions == allowContributions)&&(identical(other.expiresMs, expiresMs) || other.expiresMs == expiresMs)&&(identical(other.passcode, passcode) || other.passcode == passcode));
}


@override
int get hashCode {
    return Object.hash(runtimeType,target,title,live,allowContributions,expiresMs,passcode);
}

@override
String toString() {
    return 'NewShareInfo(target: $target, title: $title, live: $live, allowContributions: $allowContributions, expiresMs: $expiresMs, passcode: $passcode)';
}


}

/// @nodoc
abstract mixin class _$NewShareInfoCopyWith<$Res> implements $NewShareInfoCopyWith<$Res> {
  factory _$NewShareInfoCopyWith(_NewShareInfo value, $Res Function(_NewShareInfo) _then) = __$NewShareInfoCopyWithImpl;
@override @useResult
$Res call({
 ShareTargetInfo target, String title, bool live, bool allowContributions, PlatformInt64? expiresMs, String? passcode
});


@override $ShareTargetInfoCopyWith<$Res> get target;

}
/// @nodoc
class __$NewShareInfoCopyWithImpl<$Res>
    implements _$NewShareInfoCopyWith<$Res> {
  __$NewShareInfoCopyWithImpl(this._self, this._then);

  final _NewShareInfo _self;
  final $Res Function(_NewShareInfo) _then;

/// Create a copy of NewShareInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? target = null,Object? title = null,Object? live = null,Object? allowContributions = null,Object? expiresMs = freezed,Object? passcode = freezed,}) {
  return _then(_NewShareInfo(
target: null == target ? _self.target : target // ignore: cast_nullable_to_non_nullable
as ShareTargetInfo,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,live: null == live ? _self.live : live // ignore: cast_nullable_to_non_nullable
as bool,allowContributions: null == allowContributions ? _self.allowContributions : allowContributions // ignore: cast_nullable_to_non_nullable
as bool,expiresMs: freezed == expiresMs ? _self.expiresMs : expiresMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,passcode: freezed == passcode ? _self.passcode : passcode // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

/// Create a copy of NewShareInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$ShareTargetInfoCopyWith<$Res> get target {
  
  return $ShareTargetInfoCopyWith<$Res>(_self.target, (value) {
    return _then(_self.copyWith(target: value));
  });
}
}

/// @nodoc
mixin _$PeopleStatusInfo {

 bool get enabled; bool get onlyWhileCharging; bool get background; String get state; String get statusLine; String? get blockedReason; PlatformInt64 get minimumAppearances; bool get loaded; bool get syncing; PlatformInt64? get syncDone; PlatformInt64? get syncTotal; bool get running; bool get forced; String? get heldReason; PlatformInt64? get progressDone; PlatformInt64? get progressTotal;
/// Create a copy of PeopleStatusInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PeopleStatusInfoCopyWith<PeopleStatusInfo> get copyWith => _$PeopleStatusInfoCopyWithImpl<PeopleStatusInfo>(this as PeopleStatusInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as PeopleStatusInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PeopleStatusInfo&&(identical(other.enabled, _this.enabled) || other.enabled == _this.enabled)&&(identical(other.onlyWhileCharging, _this.onlyWhileCharging) || other.onlyWhileCharging == _this.onlyWhileCharging)&&(identical(other.background, _this.background) || other.background == _this.background)&&(identical(other.state, _this.state) || other.state == _this.state)&&(identical(other.statusLine, _this.statusLine) || other.statusLine == _this.statusLine)&&(identical(other.blockedReason, _this.blockedReason) || other.blockedReason == _this.blockedReason)&&(identical(other.minimumAppearances, _this.minimumAppearances) || other.minimumAppearances == _this.minimumAppearances)&&(identical(other.loaded, _this.loaded) || other.loaded == _this.loaded)&&(identical(other.syncing, _this.syncing) || other.syncing == _this.syncing)&&(identical(other.syncDone, _this.syncDone) || other.syncDone == _this.syncDone)&&(identical(other.syncTotal, _this.syncTotal) || other.syncTotal == _this.syncTotal)&&(identical(other.running, _this.running) || other.running == _this.running)&&(identical(other.forced, _this.forced) || other.forced == _this.forced)&&(identical(other.heldReason, _this.heldReason) || other.heldReason == _this.heldReason)&&(identical(other.progressDone, _this.progressDone) || other.progressDone == _this.progressDone)&&(identical(other.progressTotal, _this.progressTotal) || other.progressTotal == _this.progressTotal));
}


@override
int get hashCode {
  final _this = this as PeopleStatusInfo;
  return Object.hash(runtimeType,_this.enabled,_this.onlyWhileCharging,_this.background,_this.state,_this.statusLine,_this.blockedReason,_this.minimumAppearances,_this.loaded,_this.syncing,_this.syncDone,_this.syncTotal,_this.running,_this.forced,_this.heldReason,_this.progressDone,_this.progressTotal);
}

@override
String toString() {
  final _this = this as PeopleStatusInfo;
  return 'PeopleStatusInfo(enabled: ${_this.enabled}, onlyWhileCharging: ${_this.onlyWhileCharging}, background: ${_this.background}, state: ${_this.state}, statusLine: ${_this.statusLine}, blockedReason: ${_this.blockedReason}, minimumAppearances: ${_this.minimumAppearances}, loaded: ${_this.loaded}, syncing: ${_this.syncing}, syncDone: ${_this.syncDone}, syncTotal: ${_this.syncTotal}, running: ${_this.running}, forced: ${_this.forced}, heldReason: ${_this.heldReason}, progressDone: ${_this.progressDone}, progressTotal: ${_this.progressTotal})';
}


}

/// @nodoc
abstract mixin class $PeopleStatusInfoCopyWith<$Res>  {
  factory $PeopleStatusInfoCopyWith(PeopleStatusInfo value, $Res Function(PeopleStatusInfo) _then) = _$PeopleStatusInfoCopyWithImpl;
@useResult
$Res call({
 bool enabled, bool onlyWhileCharging, bool background, String state, String statusLine, String? blockedReason, PlatformInt64 minimumAppearances, bool loaded, bool syncing, PlatformInt64? syncDone, PlatformInt64? syncTotal, bool running, bool forced, String? heldReason, PlatformInt64? progressDone, PlatformInt64? progressTotal
});




}
/// @nodoc
class _$PeopleStatusInfoCopyWithImpl<$Res>
    implements $PeopleStatusInfoCopyWith<$Res> {
  _$PeopleStatusInfoCopyWithImpl(this._self, this._then);

  final PeopleStatusInfo _self;
  final $Res Function(PeopleStatusInfo) _then;

/// Create a copy of PeopleStatusInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? enabled = null,Object? onlyWhileCharging = null,Object? background = null,Object? state = null,Object? statusLine = null,Object? blockedReason = freezed,Object? minimumAppearances = null,Object? loaded = null,Object? syncing = null,Object? syncDone = freezed,Object? syncTotal = freezed,Object? running = null,Object? forced = null,Object? heldReason = freezed,Object? progressDone = freezed,Object? progressTotal = freezed,}) {
  return _then(PeopleStatusInfo(
enabled: null == enabled ? _self.enabled : enabled // ignore: cast_nullable_to_non_nullable
as bool,onlyWhileCharging: null == onlyWhileCharging ? _self.onlyWhileCharging : onlyWhileCharging // ignore: cast_nullable_to_non_nullable
as bool,background: null == background ? _self.background : background // ignore: cast_nullable_to_non_nullable
as bool,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as String,statusLine: null == statusLine ? _self.statusLine : statusLine // ignore: cast_nullable_to_non_nullable
as String,blockedReason: freezed == blockedReason ? _self.blockedReason : blockedReason // ignore: cast_nullable_to_non_nullable
as String?,minimumAppearances: null == minimumAppearances ? _self.minimumAppearances : minimumAppearances // ignore: cast_nullable_to_non_nullable
as PlatformInt64,loaded: null == loaded ? _self.loaded : loaded // ignore: cast_nullable_to_non_nullable
as bool,syncing: null == syncing ? _self.syncing : syncing // ignore: cast_nullable_to_non_nullable
as bool,syncDone: freezed == syncDone ? _self.syncDone : syncDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,syncTotal: freezed == syncTotal ? _self.syncTotal : syncTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,running: null == running ? _self.running : running // ignore: cast_nullable_to_non_nullable
as bool,forced: null == forced ? _self.forced : forced // ignore: cast_nullable_to_non_nullable
as bool,heldReason: freezed == heldReason ? _self.heldReason : heldReason // ignore: cast_nullable_to_non_nullable
as String?,progressDone: freezed == progressDone ? _self.progressDone : progressDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressTotal: freezed == progressTotal ? _self.progressTotal : progressTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}

}


/// Adds pattern-matching-related methods to [PeopleStatusInfo].
extension PeopleStatusInfoPatterns on PeopleStatusInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PeopleStatusInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PeopleStatusInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PeopleStatusInfo value)  $default,){
final _that = this;
switch (_that) {
case _PeopleStatusInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PeopleStatusInfo value)?  $default,){
final _that = this;
switch (_that) {
case _PeopleStatusInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( bool enabled,  bool onlyWhileCharging,  bool background,  String state,  String statusLine,  String? blockedReason,  PlatformInt64 minimumAppearances,  bool loaded,  bool syncing,  PlatformInt64? syncDone,  PlatformInt64? syncTotal,  bool running,  bool forced,  String? heldReason,  PlatformInt64? progressDone,  PlatformInt64? progressTotal)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PeopleStatusInfo() when $default != null:
return $default(_that.enabled,_that.onlyWhileCharging,_that.background,_that.state,_that.statusLine,_that.blockedReason,_that.minimumAppearances,_that.loaded,_that.syncing,_that.syncDone,_that.syncTotal,_that.running,_that.forced,_that.heldReason,_that.progressDone,_that.progressTotal);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( bool enabled,  bool onlyWhileCharging,  bool background,  String state,  String statusLine,  String? blockedReason,  PlatformInt64 minimumAppearances,  bool loaded,  bool syncing,  PlatformInt64? syncDone,  PlatformInt64? syncTotal,  bool running,  bool forced,  String? heldReason,  PlatformInt64? progressDone,  PlatformInt64? progressTotal)  $default,) {final _that = this;
switch (_that) {
case _PeopleStatusInfo():
return $default(_that.enabled,_that.onlyWhileCharging,_that.background,_that.state,_that.statusLine,_that.blockedReason,_that.minimumAppearances,_that.loaded,_that.syncing,_that.syncDone,_that.syncTotal,_that.running,_that.forced,_that.heldReason,_that.progressDone,_that.progressTotal);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( bool enabled,  bool onlyWhileCharging,  bool background,  String state,  String statusLine,  String? blockedReason,  PlatformInt64 minimumAppearances,  bool loaded,  bool syncing,  PlatformInt64? syncDone,  PlatformInt64? syncTotal,  bool running,  bool forced,  String? heldReason,  PlatformInt64? progressDone,  PlatformInt64? progressTotal)?  $default,) {final _that = this;
switch (_that) {
case _PeopleStatusInfo() when $default != null:
return $default(_that.enabled,_that.onlyWhileCharging,_that.background,_that.state,_that.statusLine,_that.blockedReason,_that.minimumAppearances,_that.loaded,_that.syncing,_that.syncDone,_that.syncTotal,_that.running,_that.forced,_that.heldReason,_that.progressDone,_that.progressTotal);case _:
  return null;

}
}

}

/// @nodoc


class _PeopleStatusInfo implements PeopleStatusInfo {
  const _PeopleStatusInfo({required this.enabled, required this.onlyWhileCharging, required this.background, required this.state, required this.statusLine, this.blockedReason, required this.minimumAppearances, required this.loaded, required this.syncing, this.syncDone, this.syncTotal, required this.running, required this.forced, this.heldReason, this.progressDone, this.progressTotal});
  

@override final  bool enabled;
@override final  bool onlyWhileCharging;
@override final  bool background;
@override final  String state;
@override final  String statusLine;
@override final  String? blockedReason;
@override final  PlatformInt64 minimumAppearances;
@override final  bool loaded;
@override final  bool syncing;
@override final  PlatformInt64? syncDone;
@override final  PlatformInt64? syncTotal;
@override final  bool running;
@override final  bool forced;
@override final  String? heldReason;
@override final  PlatformInt64? progressDone;
@override final  PlatformInt64? progressTotal;

/// Create a copy of PeopleStatusInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PeopleStatusInfoCopyWith<_PeopleStatusInfo> get copyWith => __$PeopleStatusInfoCopyWithImpl<_PeopleStatusInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PeopleStatusInfo&&(identical(other.enabled, enabled) || other.enabled == enabled)&&(identical(other.onlyWhileCharging, onlyWhileCharging) || other.onlyWhileCharging == onlyWhileCharging)&&(identical(other.background, background) || other.background == background)&&(identical(other.state, state) || other.state == state)&&(identical(other.statusLine, statusLine) || other.statusLine == statusLine)&&(identical(other.blockedReason, blockedReason) || other.blockedReason == blockedReason)&&(identical(other.minimumAppearances, minimumAppearances) || other.minimumAppearances == minimumAppearances)&&(identical(other.loaded, loaded) || other.loaded == loaded)&&(identical(other.syncing, syncing) || other.syncing == syncing)&&(identical(other.syncDone, syncDone) || other.syncDone == syncDone)&&(identical(other.syncTotal, syncTotal) || other.syncTotal == syncTotal)&&(identical(other.running, running) || other.running == running)&&(identical(other.forced, forced) || other.forced == forced)&&(identical(other.heldReason, heldReason) || other.heldReason == heldReason)&&(identical(other.progressDone, progressDone) || other.progressDone == progressDone)&&(identical(other.progressTotal, progressTotal) || other.progressTotal == progressTotal));
}


@override
int get hashCode {
    return Object.hash(runtimeType,enabled,onlyWhileCharging,background,state,statusLine,blockedReason,minimumAppearances,loaded,syncing,syncDone,syncTotal,running,forced,heldReason,progressDone,progressTotal);
}

@override
String toString() {
    return 'PeopleStatusInfo(enabled: $enabled, onlyWhileCharging: $onlyWhileCharging, background: $background, state: $state, statusLine: $statusLine, blockedReason: $blockedReason, minimumAppearances: $minimumAppearances, loaded: $loaded, syncing: $syncing, syncDone: $syncDone, syncTotal: $syncTotal, running: $running, forced: $forced, heldReason: $heldReason, progressDone: $progressDone, progressTotal: $progressTotal)';
}


}

/// @nodoc
abstract mixin class _$PeopleStatusInfoCopyWith<$Res> implements $PeopleStatusInfoCopyWith<$Res> {
  factory _$PeopleStatusInfoCopyWith(_PeopleStatusInfo value, $Res Function(_PeopleStatusInfo) _then) = __$PeopleStatusInfoCopyWithImpl;
@override @useResult
$Res call({
 bool enabled, bool onlyWhileCharging, bool background, String state, String statusLine, String? blockedReason, PlatformInt64 minimumAppearances, bool loaded, bool syncing, PlatformInt64? syncDone, PlatformInt64? syncTotal, bool running, bool forced, String? heldReason, PlatformInt64? progressDone, PlatformInt64? progressTotal
});




}
/// @nodoc
class __$PeopleStatusInfoCopyWithImpl<$Res>
    implements _$PeopleStatusInfoCopyWith<$Res> {
  __$PeopleStatusInfoCopyWithImpl(this._self, this._then);

  final _PeopleStatusInfo _self;
  final $Res Function(_PeopleStatusInfo) _then;

/// Create a copy of PeopleStatusInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? enabled = null,Object? onlyWhileCharging = null,Object? background = null,Object? state = null,Object? statusLine = null,Object? blockedReason = freezed,Object? minimumAppearances = null,Object? loaded = null,Object? syncing = null,Object? syncDone = freezed,Object? syncTotal = freezed,Object? running = null,Object? forced = null,Object? heldReason = freezed,Object? progressDone = freezed,Object? progressTotal = freezed,}) {
  return _then(_PeopleStatusInfo(
enabled: null == enabled ? _self.enabled : enabled // ignore: cast_nullable_to_non_nullable
as bool,onlyWhileCharging: null == onlyWhileCharging ? _self.onlyWhileCharging : onlyWhileCharging // ignore: cast_nullable_to_non_nullable
as bool,background: null == background ? _self.background : background // ignore: cast_nullable_to_non_nullable
as bool,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as String,statusLine: null == statusLine ? _self.statusLine : statusLine // ignore: cast_nullable_to_non_nullable
as String,blockedReason: freezed == blockedReason ? _self.blockedReason : blockedReason // ignore: cast_nullable_to_non_nullable
as String?,minimumAppearances: null == minimumAppearances ? _self.minimumAppearances : minimumAppearances // ignore: cast_nullable_to_non_nullable
as PlatformInt64,loaded: null == loaded ? _self.loaded : loaded // ignore: cast_nullable_to_non_nullable
as bool,syncing: null == syncing ? _self.syncing : syncing // ignore: cast_nullable_to_non_nullable
as bool,syncDone: freezed == syncDone ? _self.syncDone : syncDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,syncTotal: freezed == syncTotal ? _self.syncTotal : syncTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,running: null == running ? _self.running : running // ignore: cast_nullable_to_non_nullable
as bool,forced: null == forced ? _self.forced : forced // ignore: cast_nullable_to_non_nullable
as bool,heldReason: freezed == heldReason ? _self.heldReason : heldReason // ignore: cast_nullable_to_non_nullable
as String?,progressDone: freezed == progressDone ? _self.progressDone : progressDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,progressTotal: freezed == progressTotal ? _self.progressTotal : progressTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}


}

/// @nodoc
mixin _$PersonInfo {

 String get id; String? get name; bool get named; bool get hidden; String get model; PlatformInt64 get photos; String? get coverKey; PlatformInt64 get coverTurns; Float64List? get coverBox;
/// Create a copy of PersonInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PersonInfoCopyWith<PersonInfo> get copyWith => _$PersonInfoCopyWithImpl<PersonInfo>(this as PersonInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as PersonInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PersonInfo&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.name, _this.name) || other.name == _this.name)&&(identical(other.named, _this.named) || other.named == _this.named)&&(identical(other.hidden, _this.hidden) || other.hidden == _this.hidden)&&(identical(other.model, _this.model) || other.model == _this.model)&&(identical(other.photos, _this.photos) || other.photos == _this.photos)&&(identical(other.coverKey, _this.coverKey) || other.coverKey == _this.coverKey)&&(identical(other.coverTurns, _this.coverTurns) || other.coverTurns == _this.coverTurns)&&const DeepCollectionEquality().equals(other.coverBox, _this.coverBox));
}


@override
int get hashCode {
  final _this = this as PersonInfo;
  return Object.hash(runtimeType,_this.id,_this.name,_this.named,_this.hidden,_this.model,_this.photos,_this.coverKey,_this.coverTurns,const DeepCollectionEquality().hash(_this.coverBox));
}

@override
String toString() {
  final _this = this as PersonInfo;
  return 'PersonInfo(id: ${_this.id}, name: ${_this.name}, named: ${_this.named}, hidden: ${_this.hidden}, model: ${_this.model}, photos: ${_this.photos}, coverKey: ${_this.coverKey}, coverTurns: ${_this.coverTurns}, coverBox: ${_this.coverBox})';
}


}

/// @nodoc
abstract mixin class $PersonInfoCopyWith<$Res>  {
  factory $PersonInfoCopyWith(PersonInfo value, $Res Function(PersonInfo) _then) = _$PersonInfoCopyWithImpl;
@useResult
$Res call({
 String id, String? name, bool named, bool hidden, String model, PlatformInt64 photos, String? coverKey, PlatformInt64 coverTurns, Float64List? coverBox
});




}
/// @nodoc
class _$PersonInfoCopyWithImpl<$Res>
    implements $PersonInfoCopyWith<$Res> {
  _$PersonInfoCopyWithImpl(this._self, this._then);

  final PersonInfo _self;
  final $Res Function(PersonInfo) _then;

/// Create a copy of PersonInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? id = null,Object? name = freezed,Object? named = null,Object? hidden = null,Object? model = null,Object? photos = null,Object? coverKey = freezed,Object? coverTurns = null,Object? coverBox = freezed,}) {
  return _then(PersonInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,name: freezed == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String?,named: null == named ? _self.named : named // ignore: cast_nullable_to_non_nullable
as bool,hidden: null == hidden ? _self.hidden : hidden // ignore: cast_nullable_to_non_nullable
as bool,model: null == model ? _self.model : model // ignore: cast_nullable_to_non_nullable
as String,photos: null == photos ? _self.photos : photos // ignore: cast_nullable_to_non_nullable
as PlatformInt64,coverKey: freezed == coverKey ? _self.coverKey : coverKey // ignore: cast_nullable_to_non_nullable
as String?,coverTurns: null == coverTurns ? _self.coverTurns : coverTurns // ignore: cast_nullable_to_non_nullable
as PlatformInt64,coverBox: freezed == coverBox ? _self.coverBox : coverBox // ignore: cast_nullable_to_non_nullable
as Float64List?,
  ));
}

}


/// Adds pattern-matching-related methods to [PersonInfo].
extension PersonInfoPatterns on PersonInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PersonInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PersonInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PersonInfo value)  $default,){
final _that = this;
switch (_that) {
case _PersonInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PersonInfo value)?  $default,){
final _that = this;
switch (_that) {
case _PersonInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String id,  String? name,  bool named,  bool hidden,  String model,  PlatformInt64 photos,  String? coverKey,  PlatformInt64 coverTurns,  Float64List? coverBox)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PersonInfo() when $default != null:
return $default(_that.id,_that.name,_that.named,_that.hidden,_that.model,_that.photos,_that.coverKey,_that.coverTurns,_that.coverBox);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String id,  String? name,  bool named,  bool hidden,  String model,  PlatformInt64 photos,  String? coverKey,  PlatformInt64 coverTurns,  Float64List? coverBox)  $default,) {final _that = this;
switch (_that) {
case _PersonInfo():
return $default(_that.id,_that.name,_that.named,_that.hidden,_that.model,_that.photos,_that.coverKey,_that.coverTurns,_that.coverBox);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String id,  String? name,  bool named,  bool hidden,  String model,  PlatformInt64 photos,  String? coverKey,  PlatformInt64 coverTurns,  Float64List? coverBox)?  $default,) {final _that = this;
switch (_that) {
case _PersonInfo() when $default != null:
return $default(_that.id,_that.name,_that.named,_that.hidden,_that.model,_that.photos,_that.coverKey,_that.coverTurns,_that.coverBox);case _:
  return null;

}
}

}

/// @nodoc


class _PersonInfo implements PersonInfo {
  const _PersonInfo({required this.id, this.name, required this.named, required this.hidden, required this.model, required this.photos, this.coverKey, required this.coverTurns, this.coverBox});
  

@override final  String id;
@override final  String? name;
@override final  bool named;
@override final  bool hidden;
@override final  String model;
@override final  PlatformInt64 photos;
@override final  String? coverKey;
@override final  PlatformInt64 coverTurns;
@override final  Float64List? coverBox;

/// Create a copy of PersonInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PersonInfoCopyWith<_PersonInfo> get copyWith => __$PersonInfoCopyWithImpl<_PersonInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PersonInfo&&(identical(other.id, id) || other.id == id)&&(identical(other.name, name) || other.name == name)&&(identical(other.named, named) || other.named == named)&&(identical(other.hidden, hidden) || other.hidden == hidden)&&(identical(other.model, model) || other.model == model)&&(identical(other.photos, photos) || other.photos == photos)&&(identical(other.coverKey, coverKey) || other.coverKey == coverKey)&&(identical(other.coverTurns, coverTurns) || other.coverTurns == coverTurns)&&const DeepCollectionEquality().equals(other.coverBox, coverBox));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,name,named,hidden,model,photos,coverKey,coverTurns,const DeepCollectionEquality().hash(coverBox));
}

@override
String toString() {
    return 'PersonInfo(id: $id, name: $name, named: $named, hidden: $hidden, model: $model, photos: $photos, coverKey: $coverKey, coverTurns: $coverTurns, coverBox: $coverBox)';
}


}

/// @nodoc
abstract mixin class _$PersonInfoCopyWith<$Res> implements $PersonInfoCopyWith<$Res> {
  factory _$PersonInfoCopyWith(_PersonInfo value, $Res Function(_PersonInfo) _then) = __$PersonInfoCopyWithImpl;
@override @useResult
$Res call({
 String id, String? name, bool named, bool hidden, String model, PlatformInt64 photos, String? coverKey, PlatformInt64 coverTurns, Float64List? coverBox
});




}
/// @nodoc
class __$PersonInfoCopyWithImpl<$Res>
    implements _$PersonInfoCopyWith<$Res> {
  __$PersonInfoCopyWithImpl(this._self, this._then);

  final _PersonInfo _self;
  final $Res Function(_PersonInfo) _then;

/// Create a copy of PersonInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? name = freezed,Object? named = null,Object? hidden = null,Object? model = null,Object? photos = null,Object? coverKey = freezed,Object? coverTurns = null,Object? coverBox = freezed,}) {
  return _then(_PersonInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,name: freezed == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String?,named: null == named ? _self.named : named // ignore: cast_nullable_to_non_nullable
as bool,hidden: null == hidden ? _self.hidden : hidden // ignore: cast_nullable_to_non_nullable
as bool,model: null == model ? _self.model : model // ignore: cast_nullable_to_non_nullable
as String,photos: null == photos ? _self.photos : photos // ignore: cast_nullable_to_non_nullable
as PlatformInt64,coverKey: freezed == coverKey ? _self.coverKey : coverKey // ignore: cast_nullable_to_non_nullable
as String?,coverTurns: null == coverTurns ? _self.coverTurns : coverTurns // ignore: cast_nullable_to_non_nullable
as PlatformInt64,coverBox: freezed == coverBox ? _self.coverBox : coverBox // ignore: cast_nullable_to_non_nullable
as Float64List?,
  ));
}


}

/// @nodoc
mixin _$PhotoConflictDetailInfo {

 String get field; List<PhotoConflictValueInfo> get values;
/// Create a copy of PhotoConflictDetailInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PhotoConflictDetailInfoCopyWith<PhotoConflictDetailInfo> get copyWith => _$PhotoConflictDetailInfoCopyWithImpl<PhotoConflictDetailInfo>(this as PhotoConflictDetailInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as PhotoConflictDetailInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PhotoConflictDetailInfo&&(identical(other.field, _this.field) || other.field == _this.field)&&const DeepCollectionEquality().equals(other.values, _this.values));
}


@override
int get hashCode {
  final _this = this as PhotoConflictDetailInfo;
  return Object.hash(runtimeType,_this.field,const DeepCollectionEquality().hash(_this.values));
}

@override
String toString() {
  final _this = this as PhotoConflictDetailInfo;
  return 'PhotoConflictDetailInfo(field: ${_this.field}, values: ${_this.values})';
}


}

/// @nodoc
abstract mixin class $PhotoConflictDetailInfoCopyWith<$Res>  {
  factory $PhotoConflictDetailInfoCopyWith(PhotoConflictDetailInfo value, $Res Function(PhotoConflictDetailInfo) _then) = _$PhotoConflictDetailInfoCopyWithImpl;
@useResult
$Res call({
 String field, List<PhotoConflictValueInfo> values
});




}
/// @nodoc
class _$PhotoConflictDetailInfoCopyWithImpl<$Res>
    implements $PhotoConflictDetailInfoCopyWith<$Res> {
  _$PhotoConflictDetailInfoCopyWithImpl(this._self, this._then);

  final PhotoConflictDetailInfo _self;
  final $Res Function(PhotoConflictDetailInfo) _then;

/// Create a copy of PhotoConflictDetailInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? field = null,Object? values = null,}) {
  return _then(PhotoConflictDetailInfo(
field: null == field ? _self.field : field // ignore: cast_nullable_to_non_nullable
as String,values: null == values ? _self.values : values // ignore: cast_nullable_to_non_nullable
as List<PhotoConflictValueInfo>,
  ));
}

}


/// Adds pattern-matching-related methods to [PhotoConflictDetailInfo].
extension PhotoConflictDetailInfoPatterns on PhotoConflictDetailInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PhotoConflictDetailInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PhotoConflictDetailInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PhotoConflictDetailInfo value)  $default,){
final _that = this;
switch (_that) {
case _PhotoConflictDetailInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PhotoConflictDetailInfo value)?  $default,){
final _that = this;
switch (_that) {
case _PhotoConflictDetailInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String field,  List<PhotoConflictValueInfo> values)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PhotoConflictDetailInfo() when $default != null:
return $default(_that.field,_that.values);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String field,  List<PhotoConflictValueInfo> values)  $default,) {final _that = this;
switch (_that) {
case _PhotoConflictDetailInfo():
return $default(_that.field,_that.values);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String field,  List<PhotoConflictValueInfo> values)?  $default,) {final _that = this;
switch (_that) {
case _PhotoConflictDetailInfo() when $default != null:
return $default(_that.field,_that.values);case _:
  return null;

}
}

}

/// @nodoc


class _PhotoConflictDetailInfo implements PhotoConflictDetailInfo {
  const _PhotoConflictDetailInfo({required this.field, required  List<PhotoConflictValueInfo> values}): _values = values;
  

@override final  String field;
 final  List<PhotoConflictValueInfo> _values;
@override List<PhotoConflictValueInfo> get values {
  if (_values is EqualUnmodifiableListView) return _values;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_values);
}


/// Create a copy of PhotoConflictDetailInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PhotoConflictDetailInfoCopyWith<_PhotoConflictDetailInfo> get copyWith => __$PhotoConflictDetailInfoCopyWithImpl<_PhotoConflictDetailInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PhotoConflictDetailInfo&&(identical(other.field, field) || other.field == field)&&const DeepCollectionEquality().equals(other.values, _values));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field,const DeepCollectionEquality().hash(_values));
}

@override
String toString() {
    return 'PhotoConflictDetailInfo(field: $field, values: $values)';
}


}

/// @nodoc
abstract mixin class _$PhotoConflictDetailInfoCopyWith<$Res> implements $PhotoConflictDetailInfoCopyWith<$Res> {
  factory _$PhotoConflictDetailInfoCopyWith(_PhotoConflictDetailInfo value, $Res Function(_PhotoConflictDetailInfo) _then) = __$PhotoConflictDetailInfoCopyWithImpl;
@override @useResult
$Res call({
 String field, List<PhotoConflictValueInfo> values
});




}
/// @nodoc
class __$PhotoConflictDetailInfoCopyWithImpl<$Res>
    implements _$PhotoConflictDetailInfoCopyWith<$Res> {
  __$PhotoConflictDetailInfoCopyWithImpl(this._self, this._then);

  final _PhotoConflictDetailInfo _self;
  final $Res Function(_PhotoConflictDetailInfo) _then;

/// Create a copy of PhotoConflictDetailInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? field = null,Object? values = null,}) {
  return _then(_PhotoConflictDetailInfo(
field: null == field ? _self.field : field // ignore: cast_nullable_to_non_nullable
as String,values: null == values ? _self._values : values // ignore: cast_nullable_to_non_nullable
as List<PhotoConflictValueInfo>,
  ));
}


}

/// @nodoc
mixin _$PhotoConflictInfo {

 List<String> get library_; String get id; PlatformInt64? get capturedMs; String? get name; List<PhotoConflictDetailInfo> get details;
/// Create a copy of PhotoConflictInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PhotoConflictInfoCopyWith<PhotoConflictInfo> get copyWith => _$PhotoConflictInfoCopyWithImpl<PhotoConflictInfo>(this as PhotoConflictInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as PhotoConflictInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PhotoConflictInfo&&const DeepCollectionEquality().equals(other.library_, _this.library_)&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.capturedMs, _this.capturedMs) || other.capturedMs == _this.capturedMs)&&(identical(other.name, _this.name) || other.name == _this.name)&&const DeepCollectionEquality().equals(other.details, _this.details));
}


@override
int get hashCode {
  final _this = this as PhotoConflictInfo;
  return Object.hash(runtimeType,const DeepCollectionEquality().hash(_this.library_),_this.id,_this.capturedMs,_this.name,const DeepCollectionEquality().hash(_this.details));
}

@override
String toString() {
  final _this = this as PhotoConflictInfo;
  return 'PhotoConflictInfo(library_: ${_this.library_}, id: ${_this.id}, capturedMs: ${_this.capturedMs}, name: ${_this.name}, details: ${_this.details})';
}


}

/// @nodoc
abstract mixin class $PhotoConflictInfoCopyWith<$Res>  {
  factory $PhotoConflictInfoCopyWith(PhotoConflictInfo value, $Res Function(PhotoConflictInfo) _then) = _$PhotoConflictInfoCopyWithImpl;
@useResult
$Res call({
 List<String> library_, String id, PlatformInt64? capturedMs, String? name, List<PhotoConflictDetailInfo> details
});




}
/// @nodoc
class _$PhotoConflictInfoCopyWithImpl<$Res>
    implements $PhotoConflictInfoCopyWith<$Res> {
  _$PhotoConflictInfoCopyWithImpl(this._self, this._then);

  final PhotoConflictInfo _self;
  final $Res Function(PhotoConflictInfo) _then;

/// Create a copy of PhotoConflictInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? library_ = null,Object? id = null,Object? capturedMs = freezed,Object? name = freezed,Object? details = null,}) {
  return _then(PhotoConflictInfo(
library_: null == library_ ? _self.library_ : library_ // ignore: cast_nullable_to_non_nullable
as List<String>,id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,capturedMs: freezed == capturedMs ? _self.capturedMs : capturedMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,name: freezed == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String?,details: null == details ? _self.details : details // ignore: cast_nullable_to_non_nullable
as List<PhotoConflictDetailInfo>,
  ));
}

}


/// Adds pattern-matching-related methods to [PhotoConflictInfo].
extension PhotoConflictInfoPatterns on PhotoConflictInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PhotoConflictInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PhotoConflictInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PhotoConflictInfo value)  $default,){
final _that = this;
switch (_that) {
case _PhotoConflictInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PhotoConflictInfo value)?  $default,){
final _that = this;
switch (_that) {
case _PhotoConflictInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( List<String> library_,  String id,  PlatformInt64? capturedMs,  String? name,  List<PhotoConflictDetailInfo> details)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PhotoConflictInfo() when $default != null:
return $default(_that.library_,_that.id,_that.capturedMs,_that.name,_that.details);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( List<String> library_,  String id,  PlatformInt64? capturedMs,  String? name,  List<PhotoConflictDetailInfo> details)  $default,) {final _that = this;
switch (_that) {
case _PhotoConflictInfo():
return $default(_that.library_,_that.id,_that.capturedMs,_that.name,_that.details);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( List<String> library_,  String id,  PlatformInt64? capturedMs,  String? name,  List<PhotoConflictDetailInfo> details)?  $default,) {final _that = this;
switch (_that) {
case _PhotoConflictInfo() when $default != null:
return $default(_that.library_,_that.id,_that.capturedMs,_that.name,_that.details);case _:
  return null;

}
}

}

/// @nodoc


class _PhotoConflictInfo implements PhotoConflictInfo {
  const _PhotoConflictInfo({required  List<String> library_, required this.id, this.capturedMs, this.name, required  List<PhotoConflictDetailInfo> details}): _library_ = library_,_details = details;
  

 final  List<String> _library_;
@override List<String> get library_ {
  if (_library_ is EqualUnmodifiableListView) return _library_;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_library_);
}

@override final  String id;
@override final  PlatformInt64? capturedMs;
@override final  String? name;
 final  List<PhotoConflictDetailInfo> _details;
@override List<PhotoConflictDetailInfo> get details {
  if (_details is EqualUnmodifiableListView) return _details;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_details);
}


/// Create a copy of PhotoConflictInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PhotoConflictInfoCopyWith<_PhotoConflictInfo> get copyWith => __$PhotoConflictInfoCopyWithImpl<_PhotoConflictInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PhotoConflictInfo&&const DeepCollectionEquality().equals(other.library_, _library_)&&(identical(other.id, id) || other.id == id)&&(identical(other.capturedMs, capturedMs) || other.capturedMs == capturedMs)&&(identical(other.name, name) || other.name == name)&&const DeepCollectionEquality().equals(other.details, _details));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_library_),id,capturedMs,name,const DeepCollectionEquality().hash(_details));
}

@override
String toString() {
    return 'PhotoConflictInfo(library_: $library_, id: $id, capturedMs: $capturedMs, name: $name, details: $details)';
}


}

/// @nodoc
abstract mixin class _$PhotoConflictInfoCopyWith<$Res> implements $PhotoConflictInfoCopyWith<$Res> {
  factory _$PhotoConflictInfoCopyWith(_PhotoConflictInfo value, $Res Function(_PhotoConflictInfo) _then) = __$PhotoConflictInfoCopyWithImpl;
@override @useResult
$Res call({
 List<String> library_, String id, PlatformInt64? capturedMs, String? name, List<PhotoConflictDetailInfo> details
});




}
/// @nodoc
class __$PhotoConflictInfoCopyWithImpl<$Res>
    implements _$PhotoConflictInfoCopyWith<$Res> {
  __$PhotoConflictInfoCopyWithImpl(this._self, this._then);

  final _PhotoConflictInfo _self;
  final $Res Function(_PhotoConflictInfo) _then;

/// Create a copy of PhotoConflictInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? library_ = null,Object? id = null,Object? capturedMs = freezed,Object? name = freezed,Object? details = null,}) {
  return _then(_PhotoConflictInfo(
library_: null == library_ ? _self._library_ : library_ // ignore: cast_nullable_to_non_nullable
as List<String>,id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,capturedMs: freezed == capturedMs ? _self.capturedMs : capturedMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,name: freezed == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String?,details: null == details ? _self._details : details // ignore: cast_nullable_to_non_nullable
as List<PhotoConflictDetailInfo>,
  ));
}


}

/// @nodoc
mixin _$PhotoConflictValueInfo {

 String get value; String? get label; double? get latitude; double? get longitude; PlatformInt64? get size; PlatformInt64? get at; bool get shown;
/// Create a copy of PhotoConflictValueInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PhotoConflictValueInfoCopyWith<PhotoConflictValueInfo> get copyWith => _$PhotoConflictValueInfoCopyWithImpl<PhotoConflictValueInfo>(this as PhotoConflictValueInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as PhotoConflictValueInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PhotoConflictValueInfo&&(identical(other.value, _this.value) || other.value == _this.value)&&(identical(other.label, _this.label) || other.label == _this.label)&&(identical(other.latitude, _this.latitude) || other.latitude == _this.latitude)&&(identical(other.longitude, _this.longitude) || other.longitude == _this.longitude)&&(identical(other.size, _this.size) || other.size == _this.size)&&(identical(other.at, _this.at) || other.at == _this.at)&&(identical(other.shown, _this.shown) || other.shown == _this.shown));
}


@override
int get hashCode {
  final _this = this as PhotoConflictValueInfo;
  return Object.hash(runtimeType,_this.value,_this.label,_this.latitude,_this.longitude,_this.size,_this.at,_this.shown);
}

@override
String toString() {
  final _this = this as PhotoConflictValueInfo;
  return 'PhotoConflictValueInfo(value: ${_this.value}, label: ${_this.label}, latitude: ${_this.latitude}, longitude: ${_this.longitude}, size: ${_this.size}, at: ${_this.at}, shown: ${_this.shown})';
}


}

/// @nodoc
abstract mixin class $PhotoConflictValueInfoCopyWith<$Res>  {
  factory $PhotoConflictValueInfoCopyWith(PhotoConflictValueInfo value, $Res Function(PhotoConflictValueInfo) _then) = _$PhotoConflictValueInfoCopyWithImpl;
@useResult
$Res call({
 String value, String? label, double? latitude, double? longitude, PlatformInt64? size, PlatformInt64? at, bool shown
});




}
/// @nodoc
class _$PhotoConflictValueInfoCopyWithImpl<$Res>
    implements $PhotoConflictValueInfoCopyWith<$Res> {
  _$PhotoConflictValueInfoCopyWithImpl(this._self, this._then);

  final PhotoConflictValueInfo _self;
  final $Res Function(PhotoConflictValueInfo) _then;

/// Create a copy of PhotoConflictValueInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? value = null,Object? label = freezed,Object? latitude = freezed,Object? longitude = freezed,Object? size = freezed,Object? at = freezed,Object? shown = null,}) {
  return _then(PhotoConflictValueInfo(
value: null == value ? _self.value : value // ignore: cast_nullable_to_non_nullable
as String,label: freezed == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String?,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,size: freezed == size ? _self.size : size // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,at: freezed == at ? _self.at : at // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,shown: null == shown ? _self.shown : shown // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [PhotoConflictValueInfo].
extension PhotoConflictValueInfoPatterns on PhotoConflictValueInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PhotoConflictValueInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PhotoConflictValueInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PhotoConflictValueInfo value)  $default,){
final _that = this;
switch (_that) {
case _PhotoConflictValueInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PhotoConflictValueInfo value)?  $default,){
final _that = this;
switch (_that) {
case _PhotoConflictValueInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String value,  String? label,  double? latitude,  double? longitude,  PlatformInt64? size,  PlatformInt64? at,  bool shown)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PhotoConflictValueInfo() when $default != null:
return $default(_that.value,_that.label,_that.latitude,_that.longitude,_that.size,_that.at,_that.shown);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String value,  String? label,  double? latitude,  double? longitude,  PlatformInt64? size,  PlatformInt64? at,  bool shown)  $default,) {final _that = this;
switch (_that) {
case _PhotoConflictValueInfo():
return $default(_that.value,_that.label,_that.latitude,_that.longitude,_that.size,_that.at,_that.shown);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String value,  String? label,  double? latitude,  double? longitude,  PlatformInt64? size,  PlatformInt64? at,  bool shown)?  $default,) {final _that = this;
switch (_that) {
case _PhotoConflictValueInfo() when $default != null:
return $default(_that.value,_that.label,_that.latitude,_that.longitude,_that.size,_that.at,_that.shown);case _:
  return null;

}
}

}

/// @nodoc


class _PhotoConflictValueInfo implements PhotoConflictValueInfo {
  const _PhotoConflictValueInfo({required this.value, this.label, this.latitude, this.longitude, this.size, this.at, required this.shown});
  

@override final  String value;
@override final  String? label;
@override final  double? latitude;
@override final  double? longitude;
@override final  PlatformInt64? size;
@override final  PlatformInt64? at;
@override final  bool shown;

/// Create a copy of PhotoConflictValueInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PhotoConflictValueInfoCopyWith<_PhotoConflictValueInfo> get copyWith => __$PhotoConflictValueInfoCopyWithImpl<_PhotoConflictValueInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PhotoConflictValueInfo&&(identical(other.value, value) || other.value == value)&&(identical(other.label, label) || other.label == label)&&(identical(other.latitude, latitude) || other.latitude == latitude)&&(identical(other.longitude, longitude) || other.longitude == longitude)&&(identical(other.size, size) || other.size == size)&&(identical(other.at, at) || other.at == at)&&(identical(other.shown, shown) || other.shown == shown));
}


@override
int get hashCode {
    return Object.hash(runtimeType,value,label,latitude,longitude,size,at,shown);
}

@override
String toString() {
    return 'PhotoConflictValueInfo(value: $value, label: $label, latitude: $latitude, longitude: $longitude, size: $size, at: $at, shown: $shown)';
}


}

/// @nodoc
abstract mixin class _$PhotoConflictValueInfoCopyWith<$Res> implements $PhotoConflictValueInfoCopyWith<$Res> {
  factory _$PhotoConflictValueInfoCopyWith(_PhotoConflictValueInfo value, $Res Function(_PhotoConflictValueInfo) _then) = __$PhotoConflictValueInfoCopyWithImpl;
@override @useResult
$Res call({
 String value, String? label, double? latitude, double? longitude, PlatformInt64? size, PlatformInt64? at, bool shown
});




}
/// @nodoc
class __$PhotoConflictValueInfoCopyWithImpl<$Res>
    implements _$PhotoConflictValueInfoCopyWith<$Res> {
  __$PhotoConflictValueInfoCopyWithImpl(this._self, this._then);

  final _PhotoConflictValueInfo _self;
  final $Res Function(_PhotoConflictValueInfo) _then;

/// Create a copy of PhotoConflictValueInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? value = null,Object? label = freezed,Object? latitude = freezed,Object? longitude = freezed,Object? size = freezed,Object? at = freezed,Object? shown = null,}) {
  return _then(_PhotoConflictValueInfo(
value: null == value ? _self.value : value // ignore: cast_nullable_to_non_nullable
as String,label: freezed == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String?,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,size: freezed == size ? _self.size : size // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,at: freezed == at ? _self.at : at // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,shown: null == shown ? _self.shown : shown // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$PhotoDetails {

 String get name; String? get description; String? get place; String? get camera; List<String> get tags; List<String> get people; PlatformInt64? get rating; double? get latitude; double? get longitude;
/// Create a copy of PhotoDetails
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PhotoDetailsCopyWith<PhotoDetails> get copyWith => _$PhotoDetailsCopyWithImpl<PhotoDetails>(this as PhotoDetails, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as PhotoDetails;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PhotoDetails&&(identical(other.name, _this.name) || other.name == _this.name)&&(identical(other.description, _this.description) || other.description == _this.description)&&(identical(other.place, _this.place) || other.place == _this.place)&&(identical(other.camera, _this.camera) || other.camera == _this.camera)&&const DeepCollectionEquality().equals(other.tags, _this.tags)&&const DeepCollectionEquality().equals(other.people, _this.people)&&(identical(other.rating, _this.rating) || other.rating == _this.rating)&&(identical(other.latitude, _this.latitude) || other.latitude == _this.latitude)&&(identical(other.longitude, _this.longitude) || other.longitude == _this.longitude));
}


@override
int get hashCode {
  final _this = this as PhotoDetails;
  return Object.hash(runtimeType,_this.name,_this.description,_this.place,_this.camera,const DeepCollectionEquality().hash(_this.tags),const DeepCollectionEquality().hash(_this.people),_this.rating,_this.latitude,_this.longitude);
}

@override
String toString() {
  final _this = this as PhotoDetails;
  return 'PhotoDetails(name: ${_this.name}, description: ${_this.description}, place: ${_this.place}, camera: ${_this.camera}, tags: ${_this.tags}, people: ${_this.people}, rating: ${_this.rating}, latitude: ${_this.latitude}, longitude: ${_this.longitude})';
}


}

/// @nodoc
abstract mixin class $PhotoDetailsCopyWith<$Res>  {
  factory $PhotoDetailsCopyWith(PhotoDetails value, $Res Function(PhotoDetails) _then) = _$PhotoDetailsCopyWithImpl;
@useResult
$Res call({
 String name, String? description, String? place, String? camera, List<String> tags, List<String> people, PlatformInt64? rating, double? latitude, double? longitude
});




}
/// @nodoc
class _$PhotoDetailsCopyWithImpl<$Res>
    implements $PhotoDetailsCopyWith<$Res> {
  _$PhotoDetailsCopyWithImpl(this._self, this._then);

  final PhotoDetails _self;
  final $Res Function(PhotoDetails) _then;

/// Create a copy of PhotoDetails
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? name = null,Object? description = freezed,Object? place = freezed,Object? camera = freezed,Object? tags = null,Object? people = null,Object? rating = freezed,Object? latitude = freezed,Object? longitude = freezed,}) {
  return _then(PhotoDetails(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,description: freezed == description ? _self.description : description // ignore: cast_nullable_to_non_nullable
as String?,place: freezed == place ? _self.place : place // ignore: cast_nullable_to_non_nullable
as String?,camera: freezed == camera ? _self.camera : camera // ignore: cast_nullable_to_non_nullable
as String?,tags: null == tags ? _self.tags : tags // ignore: cast_nullable_to_non_nullable
as List<String>,people: null == people ? _self.people : people // ignore: cast_nullable_to_non_nullable
as List<String>,rating: freezed == rating ? _self.rating : rating // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,
  ));
}

}


/// Adds pattern-matching-related methods to [PhotoDetails].
extension PhotoDetailsPatterns on PhotoDetails {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PhotoDetails value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PhotoDetails() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PhotoDetails value)  $default,){
final _that = this;
switch (_that) {
case _PhotoDetails():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PhotoDetails value)?  $default,){
final _that = this;
switch (_that) {
case _PhotoDetails() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String name,  String? description,  String? place,  String? camera,  List<String> tags,  List<String> people,  PlatformInt64? rating,  double? latitude,  double? longitude)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PhotoDetails() when $default != null:
return $default(_that.name,_that.description,_that.place,_that.camera,_that.tags,_that.people,_that.rating,_that.latitude,_that.longitude);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String name,  String? description,  String? place,  String? camera,  List<String> tags,  List<String> people,  PlatformInt64? rating,  double? latitude,  double? longitude)  $default,) {final _that = this;
switch (_that) {
case _PhotoDetails():
return $default(_that.name,_that.description,_that.place,_that.camera,_that.tags,_that.people,_that.rating,_that.latitude,_that.longitude);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String name,  String? description,  String? place,  String? camera,  List<String> tags,  List<String> people,  PlatformInt64? rating,  double? latitude,  double? longitude)?  $default,) {final _that = this;
switch (_that) {
case _PhotoDetails() when $default != null:
return $default(_that.name,_that.description,_that.place,_that.camera,_that.tags,_that.people,_that.rating,_that.latitude,_that.longitude);case _:
  return null;

}
}

}

/// @nodoc


class _PhotoDetails implements PhotoDetails {
  const _PhotoDetails({required this.name, this.description, this.place, this.camera, required  List<String> tags, required  List<String> people, this.rating, this.latitude, this.longitude}): _tags = tags,_people = people;
  

@override final  String name;
@override final  String? description;
@override final  String? place;
@override final  String? camera;
 final  List<String> _tags;
@override List<String> get tags {
  if (_tags is EqualUnmodifiableListView) return _tags;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_tags);
}

 final  List<String> _people;
@override List<String> get people {
  if (_people is EqualUnmodifiableListView) return _people;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_people);
}

@override final  PlatformInt64? rating;
@override final  double? latitude;
@override final  double? longitude;

/// Create a copy of PhotoDetails
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PhotoDetailsCopyWith<_PhotoDetails> get copyWith => __$PhotoDetailsCopyWithImpl<_PhotoDetails>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PhotoDetails&&(identical(other.name, name) || other.name == name)&&(identical(other.description, description) || other.description == description)&&(identical(other.place, place) || other.place == place)&&(identical(other.camera, camera) || other.camera == camera)&&const DeepCollectionEquality().equals(other.tags, _tags)&&const DeepCollectionEquality().equals(other.people, _people)&&(identical(other.rating, rating) || other.rating == rating)&&(identical(other.latitude, latitude) || other.latitude == latitude)&&(identical(other.longitude, longitude) || other.longitude == longitude));
}


@override
int get hashCode {
    return Object.hash(runtimeType,name,description,place,camera,const DeepCollectionEquality().hash(_tags),const DeepCollectionEquality().hash(_people),rating,latitude,longitude);
}

@override
String toString() {
    return 'PhotoDetails(name: $name, description: $description, place: $place, camera: $camera, tags: $tags, people: $people, rating: $rating, latitude: $latitude, longitude: $longitude)';
}


}

/// @nodoc
abstract mixin class _$PhotoDetailsCopyWith<$Res> implements $PhotoDetailsCopyWith<$Res> {
  factory _$PhotoDetailsCopyWith(_PhotoDetails value, $Res Function(_PhotoDetails) _then) = __$PhotoDetailsCopyWithImpl;
@override @useResult
$Res call({
 String name, String? description, String? place, String? camera, List<String> tags, List<String> people, PlatformInt64? rating, double? latitude, double? longitude
});




}
/// @nodoc
class __$PhotoDetailsCopyWithImpl<$Res>
    implements _$PhotoDetailsCopyWith<$Res> {
  __$PhotoDetailsCopyWithImpl(this._self, this._then);

  final _PhotoDetails _self;
  final $Res Function(_PhotoDetails) _then;

/// Create a copy of PhotoDetails
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? name = null,Object? description = freezed,Object? place = freezed,Object? camera = freezed,Object? tags = null,Object? people = null,Object? rating = freezed,Object? latitude = freezed,Object? longitude = freezed,}) {
  return _then(_PhotoDetails(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,description: freezed == description ? _self.description : description // ignore: cast_nullable_to_non_nullable
as String?,place: freezed == place ? _self.place : place // ignore: cast_nullable_to_non_nullable
as String?,camera: freezed == camera ? _self.camera : camera // ignore: cast_nullable_to_non_nullable
as String?,tags: null == tags ? _self._tags : tags // ignore: cast_nullable_to_non_nullable
as List<String>,people: null == people ? _self._people : people // ignore: cast_nullable_to_non_nullable
as List<String>,rating: freezed == rating ? _self.rating : rating // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,
  ));
}


}

/// @nodoc
mixin _$PhotoInfo {

 String get key; String? get recordKey; String get name; String? get originalHash; PlatformInt64? get size; PlatformInt64? get capturedMs; PlatformInt64? get wallMs; String? get thumb; bool get favourite; bool get isLive; bool get isVideo; bool get hasMeta; PlatformInt64 get quarterTurns; bool get isPending; String? get pendingStatus; String? get pendingError; String? get stack; bool get stackPrimary; int get stackSize; double? get latitude; double? get longitude; bool get isHdr; bool get hdrChecked;
/// Create a copy of PhotoInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PhotoInfoCopyWith<PhotoInfo> get copyWith => _$PhotoInfoCopyWithImpl<PhotoInfo>(this as PhotoInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as PhotoInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PhotoInfo&&(identical(other.key, _this.key) || other.key == _this.key)&&(identical(other.recordKey, _this.recordKey) || other.recordKey == _this.recordKey)&&(identical(other.name, _this.name) || other.name == _this.name)&&(identical(other.originalHash, _this.originalHash) || other.originalHash == _this.originalHash)&&(identical(other.size, _this.size) || other.size == _this.size)&&(identical(other.capturedMs, _this.capturedMs) || other.capturedMs == _this.capturedMs)&&(identical(other.wallMs, _this.wallMs) || other.wallMs == _this.wallMs)&&(identical(other.thumb, _this.thumb) || other.thumb == _this.thumb)&&(identical(other.favourite, _this.favourite) || other.favourite == _this.favourite)&&(identical(other.isLive, _this.isLive) || other.isLive == _this.isLive)&&(identical(other.isVideo, _this.isVideo) || other.isVideo == _this.isVideo)&&(identical(other.hasMeta, _this.hasMeta) || other.hasMeta == _this.hasMeta)&&(identical(other.quarterTurns, _this.quarterTurns) || other.quarterTurns == _this.quarterTurns)&&(identical(other.isPending, _this.isPending) || other.isPending == _this.isPending)&&(identical(other.pendingStatus, _this.pendingStatus) || other.pendingStatus == _this.pendingStatus)&&(identical(other.pendingError, _this.pendingError) || other.pendingError == _this.pendingError)&&(identical(other.stack, _this.stack) || other.stack == _this.stack)&&(identical(other.stackPrimary, _this.stackPrimary) || other.stackPrimary == _this.stackPrimary)&&(identical(other.stackSize, _this.stackSize) || other.stackSize == _this.stackSize)&&(identical(other.latitude, _this.latitude) || other.latitude == _this.latitude)&&(identical(other.longitude, _this.longitude) || other.longitude == _this.longitude)&&(identical(other.isHdr, _this.isHdr) || other.isHdr == _this.isHdr)&&(identical(other.hdrChecked, _this.hdrChecked) || other.hdrChecked == _this.hdrChecked));
}


@override
int get hashCode {
  final _this = this as PhotoInfo;
  return Object.hashAll([runtimeType,_this.key,_this.recordKey,_this.name,_this.originalHash,_this.size,_this.capturedMs,_this.wallMs,_this.thumb,_this.favourite,_this.isLive,_this.isVideo,_this.hasMeta,_this.quarterTurns,_this.isPending,_this.pendingStatus,_this.pendingError,_this.stack,_this.stackPrimary,_this.stackSize,_this.latitude,_this.longitude,_this.isHdr,_this.hdrChecked]);
}

@override
String toString() {
  final _this = this as PhotoInfo;
  return 'PhotoInfo(key: ${_this.key}, recordKey: ${_this.recordKey}, name: ${_this.name}, originalHash: ${_this.originalHash}, size: ${_this.size}, capturedMs: ${_this.capturedMs}, wallMs: ${_this.wallMs}, thumb: ${_this.thumb}, favourite: ${_this.favourite}, isLive: ${_this.isLive}, isVideo: ${_this.isVideo}, hasMeta: ${_this.hasMeta}, quarterTurns: ${_this.quarterTurns}, isPending: ${_this.isPending}, pendingStatus: ${_this.pendingStatus}, pendingError: ${_this.pendingError}, stack: ${_this.stack}, stackPrimary: ${_this.stackPrimary}, stackSize: ${_this.stackSize}, latitude: ${_this.latitude}, longitude: ${_this.longitude}, isHdr: ${_this.isHdr}, hdrChecked: ${_this.hdrChecked})';
}


}

/// @nodoc
abstract mixin class $PhotoInfoCopyWith<$Res>  {
  factory $PhotoInfoCopyWith(PhotoInfo value, $Res Function(PhotoInfo) _then) = _$PhotoInfoCopyWithImpl;
@useResult
$Res call({
 String key, String? recordKey, String name, String? originalHash, PlatformInt64? size, PlatformInt64? capturedMs, PlatformInt64? wallMs, String? thumb, bool favourite, bool isLive, bool isVideo, bool hasMeta, PlatformInt64 quarterTurns, bool isPending, String? pendingStatus, String? pendingError, String? stack, bool stackPrimary, int stackSize, double? latitude, double? longitude, bool isHdr, bool hdrChecked
});




}
/// @nodoc
class _$PhotoInfoCopyWithImpl<$Res>
    implements $PhotoInfoCopyWith<$Res> {
  _$PhotoInfoCopyWithImpl(this._self, this._then);

  final PhotoInfo _self;
  final $Res Function(PhotoInfo) _then;

/// Create a copy of PhotoInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? key = null,Object? recordKey = freezed,Object? name = null,Object? originalHash = freezed,Object? size = freezed,Object? capturedMs = freezed,Object? wallMs = freezed,Object? thumb = freezed,Object? favourite = null,Object? isLive = null,Object? isVideo = null,Object? hasMeta = null,Object? quarterTurns = null,Object? isPending = null,Object? pendingStatus = freezed,Object? pendingError = freezed,Object? stack = freezed,Object? stackPrimary = null,Object? stackSize = null,Object? latitude = freezed,Object? longitude = freezed,Object? isHdr = null,Object? hdrChecked = null,}) {
  return _then(PhotoInfo(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,recordKey: freezed == recordKey ? _self.recordKey : recordKey // ignore: cast_nullable_to_non_nullable
as String?,name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,originalHash: freezed == originalHash ? _self.originalHash : originalHash // ignore: cast_nullable_to_non_nullable
as String?,size: freezed == size ? _self.size : size // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,capturedMs: freezed == capturedMs ? _self.capturedMs : capturedMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,wallMs: freezed == wallMs ? _self.wallMs : wallMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,thumb: freezed == thumb ? _self.thumb : thumb // ignore: cast_nullable_to_non_nullable
as String?,favourite: null == favourite ? _self.favourite : favourite // ignore: cast_nullable_to_non_nullable
as bool,isLive: null == isLive ? _self.isLive : isLive // ignore: cast_nullable_to_non_nullable
as bool,isVideo: null == isVideo ? _self.isVideo : isVideo // ignore: cast_nullable_to_non_nullable
as bool,hasMeta: null == hasMeta ? _self.hasMeta : hasMeta // ignore: cast_nullable_to_non_nullable
as bool,quarterTurns: null == quarterTurns ? _self.quarterTurns : quarterTurns // ignore: cast_nullable_to_non_nullable
as PlatformInt64,isPending: null == isPending ? _self.isPending : isPending // ignore: cast_nullable_to_non_nullable
as bool,pendingStatus: freezed == pendingStatus ? _self.pendingStatus : pendingStatus // ignore: cast_nullable_to_non_nullable
as String?,pendingError: freezed == pendingError ? _self.pendingError : pendingError // ignore: cast_nullable_to_non_nullable
as String?,stack: freezed == stack ? _self.stack : stack // ignore: cast_nullable_to_non_nullable
as String?,stackPrimary: null == stackPrimary ? _self.stackPrimary : stackPrimary // ignore: cast_nullable_to_non_nullable
as bool,stackSize: null == stackSize ? _self.stackSize : stackSize // ignore: cast_nullable_to_non_nullable
as int,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,isHdr: null == isHdr ? _self.isHdr : isHdr // ignore: cast_nullable_to_non_nullable
as bool,hdrChecked: null == hdrChecked ? _self.hdrChecked : hdrChecked // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [PhotoInfo].
extension PhotoInfoPatterns on PhotoInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PhotoInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PhotoInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PhotoInfo value)  $default,){
final _that = this;
switch (_that) {
case _PhotoInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PhotoInfo value)?  $default,){
final _that = this;
switch (_that) {
case _PhotoInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String key,  String? recordKey,  String name,  String? originalHash,  PlatformInt64? size,  PlatformInt64? capturedMs,  PlatformInt64? wallMs,  String? thumb,  bool favourite,  bool isLive,  bool isVideo,  bool hasMeta,  PlatformInt64 quarterTurns,  bool isPending,  String? pendingStatus,  String? pendingError,  String? stack,  bool stackPrimary,  int stackSize,  double? latitude,  double? longitude,  bool isHdr,  bool hdrChecked)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PhotoInfo() when $default != null:
return $default(_that.key,_that.recordKey,_that.name,_that.originalHash,_that.size,_that.capturedMs,_that.wallMs,_that.thumb,_that.favourite,_that.isLive,_that.isVideo,_that.hasMeta,_that.quarterTurns,_that.isPending,_that.pendingStatus,_that.pendingError,_that.stack,_that.stackPrimary,_that.stackSize,_that.latitude,_that.longitude,_that.isHdr,_that.hdrChecked);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String key,  String? recordKey,  String name,  String? originalHash,  PlatformInt64? size,  PlatformInt64? capturedMs,  PlatformInt64? wallMs,  String? thumb,  bool favourite,  bool isLive,  bool isVideo,  bool hasMeta,  PlatformInt64 quarterTurns,  bool isPending,  String? pendingStatus,  String? pendingError,  String? stack,  bool stackPrimary,  int stackSize,  double? latitude,  double? longitude,  bool isHdr,  bool hdrChecked)  $default,) {final _that = this;
switch (_that) {
case _PhotoInfo():
return $default(_that.key,_that.recordKey,_that.name,_that.originalHash,_that.size,_that.capturedMs,_that.wallMs,_that.thumb,_that.favourite,_that.isLive,_that.isVideo,_that.hasMeta,_that.quarterTurns,_that.isPending,_that.pendingStatus,_that.pendingError,_that.stack,_that.stackPrimary,_that.stackSize,_that.latitude,_that.longitude,_that.isHdr,_that.hdrChecked);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String key,  String? recordKey,  String name,  String? originalHash,  PlatformInt64? size,  PlatformInt64? capturedMs,  PlatformInt64? wallMs,  String? thumb,  bool favourite,  bool isLive,  bool isVideo,  bool hasMeta,  PlatformInt64 quarterTurns,  bool isPending,  String? pendingStatus,  String? pendingError,  String? stack,  bool stackPrimary,  int stackSize,  double? latitude,  double? longitude,  bool isHdr,  bool hdrChecked)?  $default,) {final _that = this;
switch (_that) {
case _PhotoInfo() when $default != null:
return $default(_that.key,_that.recordKey,_that.name,_that.originalHash,_that.size,_that.capturedMs,_that.wallMs,_that.thumb,_that.favourite,_that.isLive,_that.isVideo,_that.hasMeta,_that.quarterTurns,_that.isPending,_that.pendingStatus,_that.pendingError,_that.stack,_that.stackPrimary,_that.stackSize,_that.latitude,_that.longitude,_that.isHdr,_that.hdrChecked);case _:
  return null;

}
}

}

/// @nodoc


class _PhotoInfo implements PhotoInfo {
  const _PhotoInfo({required this.key, this.recordKey, required this.name, this.originalHash, this.size, this.capturedMs, this.wallMs, this.thumb, required this.favourite, required this.isLive, required this.isVideo, required this.hasMeta, required this.quarterTurns, required this.isPending, this.pendingStatus, this.pendingError, this.stack, required this.stackPrimary, required this.stackSize, this.latitude, this.longitude, required this.isHdr, required this.hdrChecked});
  

@override final  String key;
@override final  String? recordKey;
@override final  String name;
@override final  String? originalHash;
@override final  PlatformInt64? size;
@override final  PlatformInt64? capturedMs;
@override final  PlatformInt64? wallMs;
@override final  String? thumb;
@override final  bool favourite;
@override final  bool isLive;
@override final  bool isVideo;
@override final  bool hasMeta;
@override final  PlatformInt64 quarterTurns;
@override final  bool isPending;
@override final  String? pendingStatus;
@override final  String? pendingError;
@override final  String? stack;
@override final  bool stackPrimary;
@override final  int stackSize;
@override final  double? latitude;
@override final  double? longitude;
@override final  bool isHdr;
@override final  bool hdrChecked;

/// Create a copy of PhotoInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PhotoInfoCopyWith<_PhotoInfo> get copyWith => __$PhotoInfoCopyWithImpl<_PhotoInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PhotoInfo&&(identical(other.key, key) || other.key == key)&&(identical(other.recordKey, recordKey) || other.recordKey == recordKey)&&(identical(other.name, name) || other.name == name)&&(identical(other.originalHash, originalHash) || other.originalHash == originalHash)&&(identical(other.size, size) || other.size == size)&&(identical(other.capturedMs, capturedMs) || other.capturedMs == capturedMs)&&(identical(other.wallMs, wallMs) || other.wallMs == wallMs)&&(identical(other.thumb, thumb) || other.thumb == thumb)&&(identical(other.favourite, favourite) || other.favourite == favourite)&&(identical(other.isLive, isLive) || other.isLive == isLive)&&(identical(other.isVideo, isVideo) || other.isVideo == isVideo)&&(identical(other.hasMeta, hasMeta) || other.hasMeta == hasMeta)&&(identical(other.quarterTurns, quarterTurns) || other.quarterTurns == quarterTurns)&&(identical(other.isPending, isPending) || other.isPending == isPending)&&(identical(other.pendingStatus, pendingStatus) || other.pendingStatus == pendingStatus)&&(identical(other.pendingError, pendingError) || other.pendingError == pendingError)&&(identical(other.stack, stack) || other.stack == stack)&&(identical(other.stackPrimary, stackPrimary) || other.stackPrimary == stackPrimary)&&(identical(other.stackSize, stackSize) || other.stackSize == stackSize)&&(identical(other.latitude, latitude) || other.latitude == latitude)&&(identical(other.longitude, longitude) || other.longitude == longitude)&&(identical(other.isHdr, isHdr) || other.isHdr == isHdr)&&(identical(other.hdrChecked, hdrChecked) || other.hdrChecked == hdrChecked));
}


@override
int get hashCode {
    return Object.hashAll([runtimeType,key,recordKey,name,originalHash,size,capturedMs,wallMs,thumb,favourite,isLive,isVideo,hasMeta,quarterTurns,isPending,pendingStatus,pendingError,stack,stackPrimary,stackSize,latitude,longitude,isHdr,hdrChecked]);
}

@override
String toString() {
    return 'PhotoInfo(key: $key, recordKey: $recordKey, name: $name, originalHash: $originalHash, size: $size, capturedMs: $capturedMs, wallMs: $wallMs, thumb: $thumb, favourite: $favourite, isLive: $isLive, isVideo: $isVideo, hasMeta: $hasMeta, quarterTurns: $quarterTurns, isPending: $isPending, pendingStatus: $pendingStatus, pendingError: $pendingError, stack: $stack, stackPrimary: $stackPrimary, stackSize: $stackSize, latitude: $latitude, longitude: $longitude, isHdr: $isHdr, hdrChecked: $hdrChecked)';
}


}

/// @nodoc
abstract mixin class _$PhotoInfoCopyWith<$Res> implements $PhotoInfoCopyWith<$Res> {
  factory _$PhotoInfoCopyWith(_PhotoInfo value, $Res Function(_PhotoInfo) _then) = __$PhotoInfoCopyWithImpl;
@override @useResult
$Res call({
 String key, String? recordKey, String name, String? originalHash, PlatformInt64? size, PlatformInt64? capturedMs, PlatformInt64? wallMs, String? thumb, bool favourite, bool isLive, bool isVideo, bool hasMeta, PlatformInt64 quarterTurns, bool isPending, String? pendingStatus, String? pendingError, String? stack, bool stackPrimary, int stackSize, double? latitude, double? longitude, bool isHdr, bool hdrChecked
});




}
/// @nodoc
class __$PhotoInfoCopyWithImpl<$Res>
    implements _$PhotoInfoCopyWith<$Res> {
  __$PhotoInfoCopyWithImpl(this._self, this._then);

  final _PhotoInfo _self;
  final $Res Function(_PhotoInfo) _then;

/// Create a copy of PhotoInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? key = null,Object? recordKey = freezed,Object? name = null,Object? originalHash = freezed,Object? size = freezed,Object? capturedMs = freezed,Object? wallMs = freezed,Object? thumb = freezed,Object? favourite = null,Object? isLive = null,Object? isVideo = null,Object? hasMeta = null,Object? quarterTurns = null,Object? isPending = null,Object? pendingStatus = freezed,Object? pendingError = freezed,Object? stack = freezed,Object? stackPrimary = null,Object? stackSize = null,Object? latitude = freezed,Object? longitude = freezed,Object? isHdr = null,Object? hdrChecked = null,}) {
  return _then(_PhotoInfo(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,recordKey: freezed == recordKey ? _self.recordKey : recordKey // ignore: cast_nullable_to_non_nullable
as String?,name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,originalHash: freezed == originalHash ? _self.originalHash : originalHash // ignore: cast_nullable_to_non_nullable
as String?,size: freezed == size ? _self.size : size // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,capturedMs: freezed == capturedMs ? _self.capturedMs : capturedMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,wallMs: freezed == wallMs ? _self.wallMs : wallMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,thumb: freezed == thumb ? _self.thumb : thumb // ignore: cast_nullable_to_non_nullable
as String?,favourite: null == favourite ? _self.favourite : favourite // ignore: cast_nullable_to_non_nullable
as bool,isLive: null == isLive ? _self.isLive : isLive // ignore: cast_nullable_to_non_nullable
as bool,isVideo: null == isVideo ? _self.isVideo : isVideo // ignore: cast_nullable_to_non_nullable
as bool,hasMeta: null == hasMeta ? _self.hasMeta : hasMeta // ignore: cast_nullable_to_non_nullable
as bool,quarterTurns: null == quarterTurns ? _self.quarterTurns : quarterTurns // ignore: cast_nullable_to_non_nullable
as PlatformInt64,isPending: null == isPending ? _self.isPending : isPending // ignore: cast_nullable_to_non_nullable
as bool,pendingStatus: freezed == pendingStatus ? _self.pendingStatus : pendingStatus // ignore: cast_nullable_to_non_nullable
as String?,pendingError: freezed == pendingError ? _self.pendingError : pendingError // ignore: cast_nullable_to_non_nullable
as String?,stack: freezed == stack ? _self.stack : stack // ignore: cast_nullable_to_non_nullable
as String?,stackPrimary: null == stackPrimary ? _self.stackPrimary : stackPrimary // ignore: cast_nullable_to_non_nullable
as bool,stackSize: null == stackSize ? _self.stackSize : stackSize // ignore: cast_nullable_to_non_nullable
as int,latitude: freezed == latitude ? _self.latitude : latitude // ignore: cast_nullable_to_non_nullable
as double?,longitude: freezed == longitude ? _self.longitude : longitude // ignore: cast_nullable_to_non_nullable
as double?,isHdr: null == isHdr ? _self.isHdr : isHdr // ignore: cast_nullable_to_non_nullable
as bool,hdrChecked: null == hdrChecked ? _self.hdrChecked : hdrChecked // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$PhotoSearchInfo {

 bool get enabled; bool get onlyWhileCharging; bool get rebuilding; PlatformInt64? get scanDone; PlatformInt64? get scanTotal; String? get modelError;
/// Create a copy of PhotoSearchInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PhotoSearchInfoCopyWith<PhotoSearchInfo> get copyWith => _$PhotoSearchInfoCopyWithImpl<PhotoSearchInfo>(this as PhotoSearchInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as PhotoSearchInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PhotoSearchInfo&&(identical(other.enabled, _this.enabled) || other.enabled == _this.enabled)&&(identical(other.onlyWhileCharging, _this.onlyWhileCharging) || other.onlyWhileCharging == _this.onlyWhileCharging)&&(identical(other.rebuilding, _this.rebuilding) || other.rebuilding == _this.rebuilding)&&(identical(other.scanDone, _this.scanDone) || other.scanDone == _this.scanDone)&&(identical(other.scanTotal, _this.scanTotal) || other.scanTotal == _this.scanTotal)&&(identical(other.modelError, _this.modelError) || other.modelError == _this.modelError));
}


@override
int get hashCode {
  final _this = this as PhotoSearchInfo;
  return Object.hash(runtimeType,_this.enabled,_this.onlyWhileCharging,_this.rebuilding,_this.scanDone,_this.scanTotal,_this.modelError);
}

@override
String toString() {
  final _this = this as PhotoSearchInfo;
  return 'PhotoSearchInfo(enabled: ${_this.enabled}, onlyWhileCharging: ${_this.onlyWhileCharging}, rebuilding: ${_this.rebuilding}, scanDone: ${_this.scanDone}, scanTotal: ${_this.scanTotal}, modelError: ${_this.modelError})';
}


}

/// @nodoc
abstract mixin class $PhotoSearchInfoCopyWith<$Res>  {
  factory $PhotoSearchInfoCopyWith(PhotoSearchInfo value, $Res Function(PhotoSearchInfo) _then) = _$PhotoSearchInfoCopyWithImpl;
@useResult
$Res call({
 bool enabled, bool onlyWhileCharging, bool rebuilding, PlatformInt64? scanDone, PlatformInt64? scanTotal, String? modelError
});




}
/// @nodoc
class _$PhotoSearchInfoCopyWithImpl<$Res>
    implements $PhotoSearchInfoCopyWith<$Res> {
  _$PhotoSearchInfoCopyWithImpl(this._self, this._then);

  final PhotoSearchInfo _self;
  final $Res Function(PhotoSearchInfo) _then;

/// Create a copy of PhotoSearchInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? enabled = null,Object? onlyWhileCharging = null,Object? rebuilding = null,Object? scanDone = freezed,Object? scanTotal = freezed,Object? modelError = freezed,}) {
  return _then(PhotoSearchInfo(
enabled: null == enabled ? _self.enabled : enabled // ignore: cast_nullable_to_non_nullable
as bool,onlyWhileCharging: null == onlyWhileCharging ? _self.onlyWhileCharging : onlyWhileCharging // ignore: cast_nullable_to_non_nullable
as bool,rebuilding: null == rebuilding ? _self.rebuilding : rebuilding // ignore: cast_nullable_to_non_nullable
as bool,scanDone: freezed == scanDone ? _self.scanDone : scanDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,scanTotal: freezed == scanTotal ? _self.scanTotal : scanTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,modelError: freezed == modelError ? _self.modelError : modelError // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [PhotoSearchInfo].
extension PhotoSearchInfoPatterns on PhotoSearchInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PhotoSearchInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PhotoSearchInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PhotoSearchInfo value)  $default,){
final _that = this;
switch (_that) {
case _PhotoSearchInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PhotoSearchInfo value)?  $default,){
final _that = this;
switch (_that) {
case _PhotoSearchInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( bool enabled,  bool onlyWhileCharging,  bool rebuilding,  PlatformInt64? scanDone,  PlatformInt64? scanTotal,  String? modelError)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PhotoSearchInfo() when $default != null:
return $default(_that.enabled,_that.onlyWhileCharging,_that.rebuilding,_that.scanDone,_that.scanTotal,_that.modelError);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( bool enabled,  bool onlyWhileCharging,  bool rebuilding,  PlatformInt64? scanDone,  PlatformInt64? scanTotal,  String? modelError)  $default,) {final _that = this;
switch (_that) {
case _PhotoSearchInfo():
return $default(_that.enabled,_that.onlyWhileCharging,_that.rebuilding,_that.scanDone,_that.scanTotal,_that.modelError);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( bool enabled,  bool onlyWhileCharging,  bool rebuilding,  PlatformInt64? scanDone,  PlatformInt64? scanTotal,  String? modelError)?  $default,) {final _that = this;
switch (_that) {
case _PhotoSearchInfo() when $default != null:
return $default(_that.enabled,_that.onlyWhileCharging,_that.rebuilding,_that.scanDone,_that.scanTotal,_that.modelError);case _:
  return null;

}
}

}

/// @nodoc


class _PhotoSearchInfo implements PhotoSearchInfo {
  const _PhotoSearchInfo({required this.enabled, required this.onlyWhileCharging, required this.rebuilding, this.scanDone, this.scanTotal, this.modelError});
  

@override final  bool enabled;
@override final  bool onlyWhileCharging;
@override final  bool rebuilding;
@override final  PlatformInt64? scanDone;
@override final  PlatformInt64? scanTotal;
@override final  String? modelError;

/// Create a copy of PhotoSearchInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PhotoSearchInfoCopyWith<_PhotoSearchInfo> get copyWith => __$PhotoSearchInfoCopyWithImpl<_PhotoSearchInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PhotoSearchInfo&&(identical(other.enabled, enabled) || other.enabled == enabled)&&(identical(other.onlyWhileCharging, onlyWhileCharging) || other.onlyWhileCharging == onlyWhileCharging)&&(identical(other.rebuilding, rebuilding) || other.rebuilding == rebuilding)&&(identical(other.scanDone, scanDone) || other.scanDone == scanDone)&&(identical(other.scanTotal, scanTotal) || other.scanTotal == scanTotal)&&(identical(other.modelError, modelError) || other.modelError == modelError));
}


@override
int get hashCode {
    return Object.hash(runtimeType,enabled,onlyWhileCharging,rebuilding,scanDone,scanTotal,modelError);
}

@override
String toString() {
    return 'PhotoSearchInfo(enabled: $enabled, onlyWhileCharging: $onlyWhileCharging, rebuilding: $rebuilding, scanDone: $scanDone, scanTotal: $scanTotal, modelError: $modelError)';
}


}

/// @nodoc
abstract mixin class _$PhotoSearchInfoCopyWith<$Res> implements $PhotoSearchInfoCopyWith<$Res> {
  factory _$PhotoSearchInfoCopyWith(_PhotoSearchInfo value, $Res Function(_PhotoSearchInfo) _then) = __$PhotoSearchInfoCopyWithImpl;
@override @useResult
$Res call({
 bool enabled, bool onlyWhileCharging, bool rebuilding, PlatformInt64? scanDone, PlatformInt64? scanTotal, String? modelError
});




}
/// @nodoc
class __$PhotoSearchInfoCopyWithImpl<$Res>
    implements _$PhotoSearchInfoCopyWith<$Res> {
  __$PhotoSearchInfoCopyWithImpl(this._self, this._then);

  final _PhotoSearchInfo _self;
  final $Res Function(_PhotoSearchInfo) _then;

/// Create a copy of PhotoSearchInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? enabled = null,Object? onlyWhileCharging = null,Object? rebuilding = null,Object? scanDone = freezed,Object? scanTotal = freezed,Object? modelError = freezed,}) {
  return _then(_PhotoSearchInfo(
enabled: null == enabled ? _self.enabled : enabled // ignore: cast_nullable_to_non_nullable
as bool,onlyWhileCharging: null == onlyWhileCharging ? _self.onlyWhileCharging : onlyWhileCharging // ignore: cast_nullable_to_non_nullable
as bool,rebuilding: null == rebuilding ? _self.rebuilding : rebuilding // ignore: cast_nullable_to_non_nullable
as bool,scanDone: freezed == scanDone ? _self.scanDone : scanDone // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,scanTotal: freezed == scanTotal ? _self.scanTotal : scanTotal // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,modelError: freezed == modelError ? _self.modelError : modelError // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$RecoveryPhraseCheck {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RecoveryPhraseCheck);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'RecoveryPhraseCheck()';
}


}

/// @nodoc
class $RecoveryPhraseCheckCopyWith<$Res>  {
$RecoveryPhraseCheckCopyWith(RecoveryPhraseCheck _, $Res Function(RecoveryPhraseCheck) __);
}


/// Adds pattern-matching-related methods to [RecoveryPhraseCheck].
extension RecoveryPhraseCheckPatterns on RecoveryPhraseCheck {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( RecoveryPhraseCheck_Valid value)?  valid,TResult Function( RecoveryPhraseCheck_WordCount value)?  wordCount,TResult Function( RecoveryPhraseCheck_UnknownWord value)?  unknownWord,TResult Function( RecoveryPhraseCheck_Checksum value)?  checksum,required TResult orElse(),}){
final _that = this;
switch (_that) {
case RecoveryPhraseCheck_Valid() when valid != null:
return valid(_that);case RecoveryPhraseCheck_WordCount() when wordCount != null:
return wordCount(_that);case RecoveryPhraseCheck_UnknownWord() when unknownWord != null:
return unknownWord(_that);case RecoveryPhraseCheck_Checksum() when checksum != null:
return checksum(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( RecoveryPhraseCheck_Valid value)  valid,required TResult Function( RecoveryPhraseCheck_WordCount value)  wordCount,required TResult Function( RecoveryPhraseCheck_UnknownWord value)  unknownWord,required TResult Function( RecoveryPhraseCheck_Checksum value)  checksum,}){
final _that = this;
switch (_that) {
case RecoveryPhraseCheck_Valid():
return valid(_that);case RecoveryPhraseCheck_WordCount():
return wordCount(_that);case RecoveryPhraseCheck_UnknownWord():
return unknownWord(_that);case RecoveryPhraseCheck_Checksum():
return checksum(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( RecoveryPhraseCheck_Valid value)?  valid,TResult? Function( RecoveryPhraseCheck_WordCount value)?  wordCount,TResult? Function( RecoveryPhraseCheck_UnknownWord value)?  unknownWord,TResult? Function( RecoveryPhraseCheck_Checksum value)?  checksum,}){
final _that = this;
switch (_that) {
case RecoveryPhraseCheck_Valid() when valid != null:
return valid(_that);case RecoveryPhraseCheck_WordCount() when wordCount != null:
return wordCount(_that);case RecoveryPhraseCheck_UnknownWord() when unknownWord != null:
return unknownWord(_that);case RecoveryPhraseCheck_Checksum() when checksum != null:
return checksum(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function()?  valid,TResult Function( int count)?  wordCount,TResult Function( int position,  String word)?  unknownWord,TResult Function()?  checksum,required TResult orElse(),}) {final _that = this;
switch (_that) {
case RecoveryPhraseCheck_Valid() when valid != null:
return valid();case RecoveryPhraseCheck_WordCount() when wordCount != null:
return wordCount(_that.count);case RecoveryPhraseCheck_UnknownWord() when unknownWord != null:
return unknownWord(_that.position,_that.word);case RecoveryPhraseCheck_Checksum() when checksum != null:
return checksum();case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function()  valid,required TResult Function( int count)  wordCount,required TResult Function( int position,  String word)  unknownWord,required TResult Function()  checksum,}) {final _that = this;
switch (_that) {
case RecoveryPhraseCheck_Valid():
return valid();case RecoveryPhraseCheck_WordCount():
return wordCount(_that.count);case RecoveryPhraseCheck_UnknownWord():
return unknownWord(_that.position,_that.word);case RecoveryPhraseCheck_Checksum():
return checksum();}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function()?  valid,TResult? Function( int count)?  wordCount,TResult? Function( int position,  String word)?  unknownWord,TResult? Function()?  checksum,}) {final _that = this;
switch (_that) {
case RecoveryPhraseCheck_Valid() when valid != null:
return valid();case RecoveryPhraseCheck_WordCount() when wordCount != null:
return wordCount(_that.count);case RecoveryPhraseCheck_UnknownWord() when unknownWord != null:
return unknownWord(_that.position,_that.word);case RecoveryPhraseCheck_Checksum() when checksum != null:
return checksum();case _:
  return null;

}
}

}

/// @nodoc


class RecoveryPhraseCheck_Valid extends RecoveryPhraseCheck {
  const RecoveryPhraseCheck_Valid(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RecoveryPhraseCheck_Valid);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'RecoveryPhraseCheck.valid()';
}


}




/// @nodoc


class RecoveryPhraseCheck_WordCount extends RecoveryPhraseCheck {
  const RecoveryPhraseCheck_WordCount({required this.count}): super._();
  

 final  int count;

/// Create a copy of RecoveryPhraseCheck
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$RecoveryPhraseCheck_WordCountCopyWith<RecoveryPhraseCheck_WordCount> get copyWith => _$RecoveryPhraseCheck_WordCountCopyWithImpl<RecoveryPhraseCheck_WordCount>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RecoveryPhraseCheck_WordCount&&(identical(other.count, count) || other.count == count));
}


@override
int get hashCode {
    return Object.hash(runtimeType,count);
}

@override
String toString() {
    return 'RecoveryPhraseCheck.wordCount(count: $count)';
}


}

/// @nodoc
abstract mixin class $RecoveryPhraseCheck_WordCountCopyWith<$Res> implements $RecoveryPhraseCheckCopyWith<$Res> {
  factory $RecoveryPhraseCheck_WordCountCopyWith(RecoveryPhraseCheck_WordCount value, $Res Function(RecoveryPhraseCheck_WordCount) _then) = _$RecoveryPhraseCheck_WordCountCopyWithImpl;
@useResult
$Res call({
 int count
});




}
/// @nodoc
class _$RecoveryPhraseCheck_WordCountCopyWithImpl<$Res>
    implements $RecoveryPhraseCheck_WordCountCopyWith<$Res> {
  _$RecoveryPhraseCheck_WordCountCopyWithImpl(this._self, this._then);

  final RecoveryPhraseCheck_WordCount _self;
  final $Res Function(RecoveryPhraseCheck_WordCount) _then;

/// Create a copy of RecoveryPhraseCheck
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? count = null,}) {
  return _then(RecoveryPhraseCheck_WordCount(
count: null == count ? _self.count : count // ignore: cast_nullable_to_non_nullable
as int,
  ));
}


}

/// @nodoc


class RecoveryPhraseCheck_UnknownWord extends RecoveryPhraseCheck {
  const RecoveryPhraseCheck_UnknownWord({required this.position, required this.word}): super._();
  

 final  int position;
 final  String word;

/// Create a copy of RecoveryPhraseCheck
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$RecoveryPhraseCheck_UnknownWordCopyWith<RecoveryPhraseCheck_UnknownWord> get copyWith => _$RecoveryPhraseCheck_UnknownWordCopyWithImpl<RecoveryPhraseCheck_UnknownWord>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RecoveryPhraseCheck_UnknownWord&&(identical(other.position, position) || other.position == position)&&(identical(other.word, word) || other.word == word));
}


@override
int get hashCode {
    return Object.hash(runtimeType,position,word);
}

@override
String toString() {
    return 'RecoveryPhraseCheck.unknownWord(position: $position, word: $word)';
}


}

/// @nodoc
abstract mixin class $RecoveryPhraseCheck_UnknownWordCopyWith<$Res> implements $RecoveryPhraseCheckCopyWith<$Res> {
  factory $RecoveryPhraseCheck_UnknownWordCopyWith(RecoveryPhraseCheck_UnknownWord value, $Res Function(RecoveryPhraseCheck_UnknownWord) _then) = _$RecoveryPhraseCheck_UnknownWordCopyWithImpl;
@useResult
$Res call({
 int position, String word
});




}
/// @nodoc
class _$RecoveryPhraseCheck_UnknownWordCopyWithImpl<$Res>
    implements $RecoveryPhraseCheck_UnknownWordCopyWith<$Res> {
  _$RecoveryPhraseCheck_UnknownWordCopyWithImpl(this._self, this._then);

  final RecoveryPhraseCheck_UnknownWord _self;
  final $Res Function(RecoveryPhraseCheck_UnknownWord) _then;

/// Create a copy of RecoveryPhraseCheck
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? position = null,Object? word = null,}) {
  return _then(RecoveryPhraseCheck_UnknownWord(
position: null == position ? _self.position : position // ignore: cast_nullable_to_non_nullable
as int,word: null == word ? _self.word : word // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class RecoveryPhraseCheck_Checksum extends RecoveryPhraseCheck {
  const RecoveryPhraseCheck_Checksum(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RecoveryPhraseCheck_Checksum);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'RecoveryPhraseCheck.checksum()';
}


}




/// @nodoc
mixin _$ScreenCatchUp {

 CatchUpScreen get screen; IndexProgress? get progress;
/// Create a copy of ScreenCatchUp
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ScreenCatchUpCopyWith<ScreenCatchUp> get copyWith => _$ScreenCatchUpCopyWithImpl<ScreenCatchUp>(this as ScreenCatchUp, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ScreenCatchUp;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ScreenCatchUp&&(identical(other.screen, _this.screen) || other.screen == _this.screen)&&(identical(other.progress, _this.progress) || other.progress == _this.progress));
}


@override
int get hashCode {
  final _this = this as ScreenCatchUp;
  return Object.hash(runtimeType,_this.screen,_this.progress);
}

@override
String toString() {
  final _this = this as ScreenCatchUp;
  return 'ScreenCatchUp(screen: ${_this.screen}, progress: ${_this.progress})';
}


}

/// @nodoc
abstract mixin class $ScreenCatchUpCopyWith<$Res>  {
  factory $ScreenCatchUpCopyWith(ScreenCatchUp value, $Res Function(ScreenCatchUp) _then) = _$ScreenCatchUpCopyWithImpl;
@useResult
$Res call({
 CatchUpScreen screen, IndexProgress? progress
});


$IndexProgressCopyWith<$Res>? get progress;

}
/// @nodoc
class _$ScreenCatchUpCopyWithImpl<$Res>
    implements $ScreenCatchUpCopyWith<$Res> {
  _$ScreenCatchUpCopyWithImpl(this._self, this._then);

  final ScreenCatchUp _self;
  final $Res Function(ScreenCatchUp) _then;

/// Create a copy of ScreenCatchUp
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? screen = null,Object? progress = freezed,}) {
  return _then(ScreenCatchUp(
screen: null == screen ? _self.screen : screen // ignore: cast_nullable_to_non_nullable
as CatchUpScreen,progress: freezed == progress ? _self.progress : progress // ignore: cast_nullable_to_non_nullable
as IndexProgress?,
  ));
}
/// Create a copy of ScreenCatchUp
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$IndexProgressCopyWith<$Res>? get progress {
    if (_self.progress == null) {
    return null;
  }

  return $IndexProgressCopyWith<$Res>(_self.progress!, (value) {
    return _then(_self.copyWith(progress: value));
  });
}
}


/// Adds pattern-matching-related methods to [ScreenCatchUp].
extension ScreenCatchUpPatterns on ScreenCatchUp {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ScreenCatchUp value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ScreenCatchUp() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ScreenCatchUp value)  $default,){
final _that = this;
switch (_that) {
case _ScreenCatchUp():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ScreenCatchUp value)?  $default,){
final _that = this;
switch (_that) {
case _ScreenCatchUp() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( CatchUpScreen screen,  IndexProgress? progress)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ScreenCatchUp() when $default != null:
return $default(_that.screen,_that.progress);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( CatchUpScreen screen,  IndexProgress? progress)  $default,) {final _that = this;
switch (_that) {
case _ScreenCatchUp():
return $default(_that.screen,_that.progress);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( CatchUpScreen screen,  IndexProgress? progress)?  $default,) {final _that = this;
switch (_that) {
case _ScreenCatchUp() when $default != null:
return $default(_that.screen,_that.progress);case _:
  return null;

}
}

}

/// @nodoc


class _ScreenCatchUp implements ScreenCatchUp {
  const _ScreenCatchUp({required this.screen, this.progress});
  

@override final  CatchUpScreen screen;
@override final  IndexProgress? progress;

/// Create a copy of ScreenCatchUp
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ScreenCatchUpCopyWith<_ScreenCatchUp> get copyWith => __$ScreenCatchUpCopyWithImpl<_ScreenCatchUp>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ScreenCatchUp&&(identical(other.screen, screen) || other.screen == screen)&&(identical(other.progress, progress) || other.progress == progress));
}


@override
int get hashCode {
    return Object.hash(runtimeType,screen,progress);
}

@override
String toString() {
    return 'ScreenCatchUp(screen: $screen, progress: $progress)';
}


}

/// @nodoc
abstract mixin class _$ScreenCatchUpCopyWith<$Res> implements $ScreenCatchUpCopyWith<$Res> {
  factory _$ScreenCatchUpCopyWith(_ScreenCatchUp value, $Res Function(_ScreenCatchUp) _then) = __$ScreenCatchUpCopyWithImpl;
@override @useResult
$Res call({
 CatchUpScreen screen, IndexProgress? progress
});


@override $IndexProgressCopyWith<$Res>? get progress;

}
/// @nodoc
class __$ScreenCatchUpCopyWithImpl<$Res>
    implements _$ScreenCatchUpCopyWith<$Res> {
  __$ScreenCatchUpCopyWithImpl(this._self, this._then);

  final _ScreenCatchUp _self;
  final $Res Function(_ScreenCatchUp) _then;

/// Create a copy of ScreenCatchUp
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? screen = null,Object? progress = freezed,}) {
  return _then(_ScreenCatchUp(
screen: null == screen ? _self.screen : screen // ignore: cast_nullable_to_non_nullable
as CatchUpScreen,progress: freezed == progress ? _self.progress : progress // ignore: cast_nullable_to_non_nullable
as IndexProgress?,
  ));
}

/// Create a copy of ScreenCatchUp
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$IndexProgressCopyWith<$Res>? get progress {
    if (_self.progress == null) {
    return null;
  }

  return $IndexProgressCopyWith<$Res>(_self.progress!, (value) {
    return _then(_self.copyWith(progress: value));
  });
}
}

/// @nodoc
mixin _$ScrollUpdate {

 bool get fastChanged; bool get fast; Int64List get preload;
/// Create a copy of ScrollUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ScrollUpdateCopyWith<ScrollUpdate> get copyWith => _$ScrollUpdateCopyWithImpl<ScrollUpdate>(this as ScrollUpdate, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ScrollUpdate;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ScrollUpdate&&(identical(other.fastChanged, _this.fastChanged) || other.fastChanged == _this.fastChanged)&&(identical(other.fast, _this.fast) || other.fast == _this.fast)&&const DeepCollectionEquality().equals(other.preload, _this.preload));
}


@override
int get hashCode {
  final _this = this as ScrollUpdate;
  return Object.hash(runtimeType,_this.fastChanged,_this.fast,const DeepCollectionEquality().hash(_this.preload));
}

@override
String toString() {
  final _this = this as ScrollUpdate;
  return 'ScrollUpdate(fastChanged: ${_this.fastChanged}, fast: ${_this.fast}, preload: ${_this.preload})';
}


}

/// @nodoc
abstract mixin class $ScrollUpdateCopyWith<$Res>  {
  factory $ScrollUpdateCopyWith(ScrollUpdate value, $Res Function(ScrollUpdate) _then) = _$ScrollUpdateCopyWithImpl;
@useResult
$Res call({
 bool fastChanged, bool fast, Int64List preload
});




}
/// @nodoc
class _$ScrollUpdateCopyWithImpl<$Res>
    implements $ScrollUpdateCopyWith<$Res> {
  _$ScrollUpdateCopyWithImpl(this._self, this._then);

  final ScrollUpdate _self;
  final $Res Function(ScrollUpdate) _then;

/// Create a copy of ScrollUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? fastChanged = null,Object? fast = null,Object? preload = null,}) {
  return _then(ScrollUpdate(
fastChanged: null == fastChanged ? _self.fastChanged : fastChanged // ignore: cast_nullable_to_non_nullable
as bool,fast: null == fast ? _self.fast : fast // ignore: cast_nullable_to_non_nullable
as bool,preload: null == preload ? _self.preload : preload // ignore: cast_nullable_to_non_nullable
as Int64List,
  ));
}

}


/// Adds pattern-matching-related methods to [ScrollUpdate].
extension ScrollUpdatePatterns on ScrollUpdate {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ScrollUpdate value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ScrollUpdate() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ScrollUpdate value)  $default,){
final _that = this;
switch (_that) {
case _ScrollUpdate():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ScrollUpdate value)?  $default,){
final _that = this;
switch (_that) {
case _ScrollUpdate() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( bool fastChanged,  bool fast,  Int64List preload)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ScrollUpdate() when $default != null:
return $default(_that.fastChanged,_that.fast,_that.preload);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( bool fastChanged,  bool fast,  Int64List preload)  $default,) {final _that = this;
switch (_that) {
case _ScrollUpdate():
return $default(_that.fastChanged,_that.fast,_that.preload);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( bool fastChanged,  bool fast,  Int64List preload)?  $default,) {final _that = this;
switch (_that) {
case _ScrollUpdate() when $default != null:
return $default(_that.fastChanged,_that.fast,_that.preload);case _:
  return null;

}
}

}

/// @nodoc


class _ScrollUpdate implements ScrollUpdate {
  const _ScrollUpdate({required this.fastChanged, required this.fast, required this.preload});
  

@override final  bool fastChanged;
@override final  bool fast;
@override final  Int64List preload;

/// Create a copy of ScrollUpdate
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ScrollUpdateCopyWith<_ScrollUpdate> get copyWith => __$ScrollUpdateCopyWithImpl<_ScrollUpdate>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ScrollUpdate&&(identical(other.fastChanged, fastChanged) || other.fastChanged == fastChanged)&&(identical(other.fast, fast) || other.fast == fast)&&const DeepCollectionEquality().equals(other.preload, preload));
}


@override
int get hashCode {
    return Object.hash(runtimeType,fastChanged,fast,const DeepCollectionEquality().hash(preload));
}

@override
String toString() {
    return 'ScrollUpdate(fastChanged: $fastChanged, fast: $fast, preload: $preload)';
}


}

/// @nodoc
abstract mixin class _$ScrollUpdateCopyWith<$Res> implements $ScrollUpdateCopyWith<$Res> {
  factory _$ScrollUpdateCopyWith(_ScrollUpdate value, $Res Function(_ScrollUpdate) _then) = __$ScrollUpdateCopyWithImpl;
@override @useResult
$Res call({
 bool fastChanged, bool fast, Int64List preload
});




}
/// @nodoc
class __$ScrollUpdateCopyWithImpl<$Res>
    implements _$ScrollUpdateCopyWith<$Res> {
  __$ScrollUpdateCopyWithImpl(this._self, this._then);

  final _ScrollUpdate _self;
  final $Res Function(_ScrollUpdate) _then;

/// Create a copy of ScrollUpdate
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? fastChanged = null,Object? fast = null,Object? preload = null,}) {
  return _then(_ScrollUpdate(
fastChanged: null == fastChanged ? _self.fastChanged : fastChanged // ignore: cast_nullable_to_non_nullable
as bool,fast: null == fast ? _self.fast : fast // ignore: cast_nullable_to_non_nullable
as bool,preload: null == preload ? _self.preload : preload // ignore: cast_nullable_to_non_nullable
as Int64List,
  ));
}


}

/// @nodoc
mixin _$ScrubMark {

 String get label; double get at;
/// Create a copy of ScrubMark
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ScrubMarkCopyWith<ScrubMark> get copyWith => _$ScrubMarkCopyWithImpl<ScrubMark>(this as ScrubMark, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as ScrubMark;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ScrubMark&&(identical(other.label, _this.label) || other.label == _this.label)&&(identical(other.at, _this.at) || other.at == _this.at));
}


@override
int get hashCode {
  final _this = this as ScrubMark;
  return Object.hash(runtimeType,_this.label,_this.at);
}

@override
String toString() {
  final _this = this as ScrubMark;
  return 'ScrubMark(label: ${_this.label}, at: ${_this.at})';
}


}

/// @nodoc
abstract mixin class $ScrubMarkCopyWith<$Res>  {
  factory $ScrubMarkCopyWith(ScrubMark value, $Res Function(ScrubMark) _then) = _$ScrubMarkCopyWithImpl;
@useResult
$Res call({
 String label, double at
});




}
/// @nodoc
class _$ScrubMarkCopyWithImpl<$Res>
    implements $ScrubMarkCopyWith<$Res> {
  _$ScrubMarkCopyWithImpl(this._self, this._then);

  final ScrubMark _self;
  final $Res Function(ScrubMark) _then;

/// Create a copy of ScrubMark
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? label = null,Object? at = null,}) {
  return _then(ScrubMark(
label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,at: null == at ? _self.at : at // ignore: cast_nullable_to_non_nullable
as double,
  ));
}

}


/// Adds pattern-matching-related methods to [ScrubMark].
extension ScrubMarkPatterns on ScrubMark {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _ScrubMark value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _ScrubMark() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _ScrubMark value)  $default,){
final _that = this;
switch (_that) {
case _ScrubMark():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _ScrubMark value)?  $default,){
final _that = this;
switch (_that) {
case _ScrubMark() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String label,  double at)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _ScrubMark() when $default != null:
return $default(_that.label,_that.at);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String label,  double at)  $default,) {final _that = this;
switch (_that) {
case _ScrubMark():
return $default(_that.label,_that.at);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String label,  double at)?  $default,) {final _that = this;
switch (_that) {
case _ScrubMark() when $default != null:
return $default(_that.label,_that.at);case _:
  return null;

}
}

}

/// @nodoc


class _ScrubMark implements ScrubMark {
  const _ScrubMark({required this.label, required this.at});
  

@override final  String label;
@override final  double at;

/// Create a copy of ScrubMark
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$ScrubMarkCopyWith<_ScrubMark> get copyWith => __$ScrubMarkCopyWithImpl<_ScrubMark>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _ScrubMark&&(identical(other.label, label) || other.label == label)&&(identical(other.at, at) || other.at == at));
}


@override
int get hashCode {
    return Object.hash(runtimeType,label,at);
}

@override
String toString() {
    return 'ScrubMark(label: $label, at: $at)';
}


}

/// @nodoc
abstract mixin class _$ScrubMarkCopyWith<$Res> implements $ScrubMarkCopyWith<$Res> {
  factory _$ScrubMarkCopyWith(_ScrubMark value, $Res Function(_ScrubMark) _then) = __$ScrubMarkCopyWithImpl;
@override @useResult
$Res call({
 String label, double at
});




}
/// @nodoc
class __$ScrubMarkCopyWithImpl<$Res>
    implements _$ScrubMarkCopyWith<$Res> {
  __$ScrubMarkCopyWithImpl(this._self, this._then);

  final _ScrubMark _self;
  final $Res Function(_ScrubMark) _then;

/// Create a copy of ScrubMark
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? label = null,Object? at = null,}) {
  return _then(_ScrubMark(
label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,at: null == at ? _self.at : at // ignore: cast_nullable_to_non_nullable
as double,
  ));
}


}

/// @nodoc
mixin _$ShareTargetInfo {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ShareTargetInfo);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'ShareTargetInfo()';
}


}

/// @nodoc
class $ShareTargetInfoCopyWith<$Res>  {
$ShareTargetInfoCopyWith(ShareTargetInfo _, $Res Function(ShareTargetInfo) __);
}


/// Adds pattern-matching-related methods to [ShareTargetInfo].
extension ShareTargetInfoPatterns on ShareTargetInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( ShareTargetInfo_Photos value)?  photos,TResult Function( ShareTargetInfo_Albums value)?  albums,TResult Function( ShareTargetInfo_Files value)?  files,required TResult orElse(),}){
final _that = this;
switch (_that) {
case ShareTargetInfo_Photos() when photos != null:
return photos(_that);case ShareTargetInfo_Albums() when albums != null:
return albums(_that);case ShareTargetInfo_Files() when files != null:
return files(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( ShareTargetInfo_Photos value)  photos,required TResult Function( ShareTargetInfo_Albums value)  albums,required TResult Function( ShareTargetInfo_Files value)  files,}){
final _that = this;
switch (_that) {
case ShareTargetInfo_Photos():
return photos(_that);case ShareTargetInfo_Albums():
return albums(_that);case ShareTargetInfo_Files():
return files(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( ShareTargetInfo_Photos value)?  photos,TResult? Function( ShareTargetInfo_Albums value)?  albums,TResult? Function( ShareTargetInfo_Files value)?  files,}){
final _that = this;
switch (_that) {
case ShareTargetInfo_Photos() when photos != null:
return photos(_that);case ShareTargetInfo_Albums() when albums != null:
return albums(_that);case ShareTargetInfo_Files() when files != null:
return files(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( List<String> keys)?  photos,TResult Function( List<String> names)?  albums,TResult Function( List<SharedFileInfo> items)?  files,required TResult orElse(),}) {final _that = this;
switch (_that) {
case ShareTargetInfo_Photos() when photos != null:
return photos(_that.keys);case ShareTargetInfo_Albums() when albums != null:
return albums(_that.names);case ShareTargetInfo_Files() when files != null:
return files(_that.items);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( List<String> keys)  photos,required TResult Function( List<String> names)  albums,required TResult Function( List<SharedFileInfo> items)  files,}) {final _that = this;
switch (_that) {
case ShareTargetInfo_Photos():
return photos(_that.keys);case ShareTargetInfo_Albums():
return albums(_that.names);case ShareTargetInfo_Files():
return files(_that.items);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( List<String> keys)?  photos,TResult? Function( List<String> names)?  albums,TResult? Function( List<SharedFileInfo> items)?  files,}) {final _that = this;
switch (_that) {
case ShareTargetInfo_Photos() when photos != null:
return photos(_that.keys);case ShareTargetInfo_Albums() when albums != null:
return albums(_that.names);case ShareTargetInfo_Files() when files != null:
return files(_that.items);case _:
  return null;

}
}

}

/// @nodoc


class ShareTargetInfo_Photos extends ShareTargetInfo {
  const ShareTargetInfo_Photos({required  List<String> keys}): _keys = keys,super._();
  

 final  List<String> _keys;
 List<String> get keys {
  if (_keys is EqualUnmodifiableListView) return _keys;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_keys);
}


/// Create a copy of ShareTargetInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ShareTargetInfo_PhotosCopyWith<ShareTargetInfo_Photos> get copyWith => _$ShareTargetInfo_PhotosCopyWithImpl<ShareTargetInfo_Photos>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ShareTargetInfo_Photos&&const DeepCollectionEquality().equals(other.keys, _keys));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_keys));
}

@override
String toString() {
    return 'ShareTargetInfo.photos(keys: $keys)';
}


}

/// @nodoc
abstract mixin class $ShareTargetInfo_PhotosCopyWith<$Res> implements $ShareTargetInfoCopyWith<$Res> {
  factory $ShareTargetInfo_PhotosCopyWith(ShareTargetInfo_Photos value, $Res Function(ShareTargetInfo_Photos) _then) = _$ShareTargetInfo_PhotosCopyWithImpl;
@useResult
$Res call({
 List<String> keys
});




}
/// @nodoc
class _$ShareTargetInfo_PhotosCopyWithImpl<$Res>
    implements $ShareTargetInfo_PhotosCopyWith<$Res> {
  _$ShareTargetInfo_PhotosCopyWithImpl(this._self, this._then);

  final ShareTargetInfo_Photos _self;
  final $Res Function(ShareTargetInfo_Photos) _then;

/// Create a copy of ShareTargetInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? keys = null,}) {
  return _then(ShareTargetInfo_Photos(
keys: null == keys ? _self._keys : keys // ignore: cast_nullable_to_non_nullable
as List<String>,
  ));
}


}

/// @nodoc


class ShareTargetInfo_Albums extends ShareTargetInfo {
  const ShareTargetInfo_Albums({required  List<String> names}): _names = names,super._();
  

 final  List<String> _names;
 List<String> get names {
  if (_names is EqualUnmodifiableListView) return _names;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_names);
}


/// Create a copy of ShareTargetInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ShareTargetInfo_AlbumsCopyWith<ShareTargetInfo_Albums> get copyWith => _$ShareTargetInfo_AlbumsCopyWithImpl<ShareTargetInfo_Albums>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ShareTargetInfo_Albums&&const DeepCollectionEquality().equals(other.names, _names));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_names));
}

@override
String toString() {
    return 'ShareTargetInfo.albums(names: $names)';
}


}

/// @nodoc
abstract mixin class $ShareTargetInfo_AlbumsCopyWith<$Res> implements $ShareTargetInfoCopyWith<$Res> {
  factory $ShareTargetInfo_AlbumsCopyWith(ShareTargetInfo_Albums value, $Res Function(ShareTargetInfo_Albums) _then) = _$ShareTargetInfo_AlbumsCopyWithImpl;
@useResult
$Res call({
 List<String> names
});




}
/// @nodoc
class _$ShareTargetInfo_AlbumsCopyWithImpl<$Res>
    implements $ShareTargetInfo_AlbumsCopyWith<$Res> {
  _$ShareTargetInfo_AlbumsCopyWithImpl(this._self, this._then);

  final ShareTargetInfo_Albums _self;
  final $Res Function(ShareTargetInfo_Albums) _then;

/// Create a copy of ShareTargetInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? names = null,}) {
  return _then(ShareTargetInfo_Albums(
names: null == names ? _self._names : names // ignore: cast_nullable_to_non_nullable
as List<String>,
  ));
}


}

/// @nodoc


class ShareTargetInfo_Files extends ShareTargetInfo {
  const ShareTargetInfo_Files({required  List<SharedFileInfo> items}): _items = items,super._();
  

 final  List<SharedFileInfo> _items;
 List<SharedFileInfo> get items {
  if (_items is EqualUnmodifiableListView) return _items;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_items);
}


/// Create a copy of ShareTargetInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ShareTargetInfo_FilesCopyWith<ShareTargetInfo_Files> get copyWith => _$ShareTargetInfo_FilesCopyWithImpl<ShareTargetInfo_Files>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ShareTargetInfo_Files&&const DeepCollectionEquality().equals(other.items, _items));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_items));
}

@override
String toString() {
    return 'ShareTargetInfo.files(items: $items)';
}


}

/// @nodoc
abstract mixin class $ShareTargetInfo_FilesCopyWith<$Res> implements $ShareTargetInfoCopyWith<$Res> {
  factory $ShareTargetInfo_FilesCopyWith(ShareTargetInfo_Files value, $Res Function(ShareTargetInfo_Files) _then) = _$ShareTargetInfo_FilesCopyWithImpl;
@useResult
$Res call({
 List<SharedFileInfo> items
});




}
/// @nodoc
class _$ShareTargetInfo_FilesCopyWithImpl<$Res>
    implements $ShareTargetInfo_FilesCopyWith<$Res> {
  _$ShareTargetInfo_FilesCopyWithImpl(this._self, this._then);

  final ShareTargetInfo_Files _self;
  final $Res Function(ShareTargetInfo_Files) _then;

/// Create a copy of ShareTargetInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? items = null,}) {
  return _then(ShareTargetInfo_Files(
items: null == items ? _self._items : items // ignore: cast_nullable_to_non_nullable
as List<SharedFileInfo>,
  ));
}


}

/// @nodoc
mixin _$SharedFileInfo {

 List<String> get path; bool get isFolder; String? get id;
/// Create a copy of SharedFileInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SharedFileInfoCopyWith<SharedFileInfo> get copyWith => _$SharedFileInfoCopyWithImpl<SharedFileInfo>(this as SharedFileInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as SharedFileInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is SharedFileInfo&&const DeepCollectionEquality().equals(other.path, _this.path)&&(identical(other.isFolder, _this.isFolder) || other.isFolder == _this.isFolder)&&(identical(other.id, _this.id) || other.id == _this.id));
}


@override
int get hashCode {
  final _this = this as SharedFileInfo;
  return Object.hash(runtimeType,const DeepCollectionEquality().hash(_this.path),_this.isFolder,_this.id);
}

@override
String toString() {
  final _this = this as SharedFileInfo;
  return 'SharedFileInfo(path: ${_this.path}, isFolder: ${_this.isFolder}, id: ${_this.id})';
}


}

/// @nodoc
abstract mixin class $SharedFileInfoCopyWith<$Res>  {
  factory $SharedFileInfoCopyWith(SharedFileInfo value, $Res Function(SharedFileInfo) _then) = _$SharedFileInfoCopyWithImpl;
@useResult
$Res call({
 List<String> path, bool isFolder, String? id
});




}
/// @nodoc
class _$SharedFileInfoCopyWithImpl<$Res>
    implements $SharedFileInfoCopyWith<$Res> {
  _$SharedFileInfoCopyWithImpl(this._self, this._then);

  final SharedFileInfo _self;
  final $Res Function(SharedFileInfo) _then;

/// Create a copy of SharedFileInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? path = null,Object? isFolder = null,Object? id = freezed,}) {
  return _then(SharedFileInfo(
path: null == path ? _self.path : path // ignore: cast_nullable_to_non_nullable
as List<String>,isFolder: null == isFolder ? _self.isFolder : isFolder // ignore: cast_nullable_to_non_nullable
as bool,id: freezed == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [SharedFileInfo].
extension SharedFileInfoPatterns on SharedFileInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _SharedFileInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _SharedFileInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _SharedFileInfo value)  $default,){
final _that = this;
switch (_that) {
case _SharedFileInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _SharedFileInfo value)?  $default,){
final _that = this;
switch (_that) {
case _SharedFileInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( List<String> path,  bool isFolder,  String? id)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _SharedFileInfo() when $default != null:
return $default(_that.path,_that.isFolder,_that.id);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( List<String> path,  bool isFolder,  String? id)  $default,) {final _that = this;
switch (_that) {
case _SharedFileInfo():
return $default(_that.path,_that.isFolder,_that.id);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( List<String> path,  bool isFolder,  String? id)?  $default,) {final _that = this;
switch (_that) {
case _SharedFileInfo() when $default != null:
return $default(_that.path,_that.isFolder,_that.id);case _:
  return null;

}
}

}

/// @nodoc


class _SharedFileInfo implements SharedFileInfo {
  const _SharedFileInfo({required  List<String> path, required this.isFolder, this.id}): _path = path;
  

 final  List<String> _path;
@override List<String> get path {
  if (_path is EqualUnmodifiableListView) return _path;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_path);
}

@override final  bool isFolder;
@override final  String? id;

/// Create a copy of SharedFileInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$SharedFileInfoCopyWith<_SharedFileInfo> get copyWith => __$SharedFileInfoCopyWithImpl<_SharedFileInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _SharedFileInfo&&const DeepCollectionEquality().equals(other.path, _path)&&(identical(other.isFolder, isFolder) || other.isFolder == isFolder)&&(identical(other.id, id) || other.id == id));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_path),isFolder,id);
}

@override
String toString() {
    return 'SharedFileInfo(path: $path, isFolder: $isFolder, id: $id)';
}


}

/// @nodoc
abstract mixin class _$SharedFileInfoCopyWith<$Res> implements $SharedFileInfoCopyWith<$Res> {
  factory _$SharedFileInfoCopyWith(_SharedFileInfo value, $Res Function(_SharedFileInfo) _then) = __$SharedFileInfoCopyWithImpl;
@override @useResult
$Res call({
 List<String> path, bool isFolder, String? id
});




}
/// @nodoc
class __$SharedFileInfoCopyWithImpl<$Res>
    implements _$SharedFileInfoCopyWith<$Res> {
  __$SharedFileInfoCopyWithImpl(this._self, this._then);

  final _SharedFileInfo _self;
  final $Res Function(_SharedFileInfo) _then;

/// Create a copy of SharedFileInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? path = null,Object? isFolder = null,Object? id = freezed,}) {
  return _then(_SharedFileInfo(
path: null == path ? _self._path : path // ignore: cast_nullable_to_non_nullable
as List<String>,isFolder: null == isFolder ? _self.isFolder : isFolder // ignore: cast_nullable_to_non_nullable
as bool,id: freezed == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$SharedLinkInfo {

 String get id; String get title; bool get live; PlatformInt64 get memberCount; bool get allowsContributions; PlatformInt64 get inboxCount; bool get expired;
/// Create a copy of SharedLinkInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SharedLinkInfoCopyWith<SharedLinkInfo> get copyWith => _$SharedLinkInfoCopyWithImpl<SharedLinkInfo>(this as SharedLinkInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as SharedLinkInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is SharedLinkInfo&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.title, _this.title) || other.title == _this.title)&&(identical(other.live, _this.live) || other.live == _this.live)&&(identical(other.memberCount, _this.memberCount) || other.memberCount == _this.memberCount)&&(identical(other.allowsContributions, _this.allowsContributions) || other.allowsContributions == _this.allowsContributions)&&(identical(other.inboxCount, _this.inboxCount) || other.inboxCount == _this.inboxCount)&&(identical(other.expired, _this.expired) || other.expired == _this.expired));
}


@override
int get hashCode {
  final _this = this as SharedLinkInfo;
  return Object.hash(runtimeType,_this.id,_this.title,_this.live,_this.memberCount,_this.allowsContributions,_this.inboxCount,_this.expired);
}

@override
String toString() {
  final _this = this as SharedLinkInfo;
  return 'SharedLinkInfo(id: ${_this.id}, title: ${_this.title}, live: ${_this.live}, memberCount: ${_this.memberCount}, allowsContributions: ${_this.allowsContributions}, inboxCount: ${_this.inboxCount}, expired: ${_this.expired})';
}


}

/// @nodoc
abstract mixin class $SharedLinkInfoCopyWith<$Res>  {
  factory $SharedLinkInfoCopyWith(SharedLinkInfo value, $Res Function(SharedLinkInfo) _then) = _$SharedLinkInfoCopyWithImpl;
@useResult
$Res call({
 String id, String title, bool live, PlatformInt64 memberCount, bool allowsContributions, PlatformInt64 inboxCount, bool expired
});




}
/// @nodoc
class _$SharedLinkInfoCopyWithImpl<$Res>
    implements $SharedLinkInfoCopyWith<$Res> {
  _$SharedLinkInfoCopyWithImpl(this._self, this._then);

  final SharedLinkInfo _self;
  final $Res Function(SharedLinkInfo) _then;

/// Create a copy of SharedLinkInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? id = null,Object? title = null,Object? live = null,Object? memberCount = null,Object? allowsContributions = null,Object? inboxCount = null,Object? expired = null,}) {
  return _then(SharedLinkInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,live: null == live ? _self.live : live // ignore: cast_nullable_to_non_nullable
as bool,memberCount: null == memberCount ? _self.memberCount : memberCount // ignore: cast_nullable_to_non_nullable
as PlatformInt64,allowsContributions: null == allowsContributions ? _self.allowsContributions : allowsContributions // ignore: cast_nullable_to_non_nullable
as bool,inboxCount: null == inboxCount ? _self.inboxCount : inboxCount // ignore: cast_nullable_to_non_nullable
as PlatformInt64,expired: null == expired ? _self.expired : expired // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [SharedLinkInfo].
extension SharedLinkInfoPatterns on SharedLinkInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _SharedLinkInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _SharedLinkInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _SharedLinkInfo value)  $default,){
final _that = this;
switch (_that) {
case _SharedLinkInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _SharedLinkInfo value)?  $default,){
final _that = this;
switch (_that) {
case _SharedLinkInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String id,  String title,  bool live,  PlatformInt64 memberCount,  bool allowsContributions,  PlatformInt64 inboxCount,  bool expired)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _SharedLinkInfo() when $default != null:
return $default(_that.id,_that.title,_that.live,_that.memberCount,_that.allowsContributions,_that.inboxCount,_that.expired);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String id,  String title,  bool live,  PlatformInt64 memberCount,  bool allowsContributions,  PlatformInt64 inboxCount,  bool expired)  $default,) {final _that = this;
switch (_that) {
case _SharedLinkInfo():
return $default(_that.id,_that.title,_that.live,_that.memberCount,_that.allowsContributions,_that.inboxCount,_that.expired);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String id,  String title,  bool live,  PlatformInt64 memberCount,  bool allowsContributions,  PlatformInt64 inboxCount,  bool expired)?  $default,) {final _that = this;
switch (_that) {
case _SharedLinkInfo() when $default != null:
return $default(_that.id,_that.title,_that.live,_that.memberCount,_that.allowsContributions,_that.inboxCount,_that.expired);case _:
  return null;

}
}

}

/// @nodoc


class _SharedLinkInfo implements SharedLinkInfo {
  const _SharedLinkInfo({required this.id, required this.title, required this.live, required this.memberCount, required this.allowsContributions, required this.inboxCount, required this.expired});
  

@override final  String id;
@override final  String title;
@override final  bool live;
@override final  PlatformInt64 memberCount;
@override final  bool allowsContributions;
@override final  PlatformInt64 inboxCount;
@override final  bool expired;

/// Create a copy of SharedLinkInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$SharedLinkInfoCopyWith<_SharedLinkInfo> get copyWith => __$SharedLinkInfoCopyWithImpl<_SharedLinkInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _SharedLinkInfo&&(identical(other.id, id) || other.id == id)&&(identical(other.title, title) || other.title == title)&&(identical(other.live, live) || other.live == live)&&(identical(other.memberCount, memberCount) || other.memberCount == memberCount)&&(identical(other.allowsContributions, allowsContributions) || other.allowsContributions == allowsContributions)&&(identical(other.inboxCount, inboxCount) || other.inboxCount == inboxCount)&&(identical(other.expired, expired) || other.expired == expired));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,title,live,memberCount,allowsContributions,inboxCount,expired);
}

@override
String toString() {
    return 'SharedLinkInfo(id: $id, title: $title, live: $live, memberCount: $memberCount, allowsContributions: $allowsContributions, inboxCount: $inboxCount, expired: $expired)';
}


}

/// @nodoc
abstract mixin class _$SharedLinkInfoCopyWith<$Res> implements $SharedLinkInfoCopyWith<$Res> {
  factory _$SharedLinkInfoCopyWith(_SharedLinkInfo value, $Res Function(_SharedLinkInfo) _then) = __$SharedLinkInfoCopyWithImpl;
@override @useResult
$Res call({
 String id, String title, bool live, PlatformInt64 memberCount, bool allowsContributions, PlatformInt64 inboxCount, bool expired
});




}
/// @nodoc
class __$SharedLinkInfoCopyWithImpl<$Res>
    implements _$SharedLinkInfoCopyWith<$Res> {
  __$SharedLinkInfoCopyWithImpl(this._self, this._then);

  final _SharedLinkInfo _self;
  final $Res Function(_SharedLinkInfo) _then;

/// Create a copy of SharedLinkInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? title = null,Object? live = null,Object? memberCount = null,Object? allowsContributions = null,Object? inboxCount = null,Object? expired = null,}) {
  return _then(_SharedLinkInfo(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,live: null == live ? _self.live : live // ignore: cast_nullable_to_non_nullable
as bool,memberCount: null == memberCount ? _self.memberCount : memberCount // ignore: cast_nullable_to_non_nullable
as PlatformInt64,allowsContributions: null == allowsContributions ? _self.allowsContributions : allowsContributions // ignore: cast_nullable_to_non_nullable
as bool,inboxCount: null == inboxCount ? _self.inboxCount : inboxCount // ignore: cast_nullable_to_non_nullable
as PlatformInt64,expired: null == expired ? _self.expired : expired // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$StoreDiagnosticsField {

 String get key; String? get value;
/// Create a copy of StoreDiagnosticsField
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$StoreDiagnosticsFieldCopyWith<StoreDiagnosticsField> get copyWith => _$StoreDiagnosticsFieldCopyWithImpl<StoreDiagnosticsField>(this as StoreDiagnosticsField, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as StoreDiagnosticsField;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is StoreDiagnosticsField&&(identical(other.key, _this.key) || other.key == _this.key)&&(identical(other.value, _this.value) || other.value == _this.value));
}


@override
int get hashCode {
  final _this = this as StoreDiagnosticsField;
  return Object.hash(runtimeType,_this.key,_this.value);
}

@override
String toString() {
  final _this = this as StoreDiagnosticsField;
  return 'StoreDiagnosticsField(key: ${_this.key}, value: ${_this.value})';
}


}

/// @nodoc
abstract mixin class $StoreDiagnosticsFieldCopyWith<$Res>  {
  factory $StoreDiagnosticsFieldCopyWith(StoreDiagnosticsField value, $Res Function(StoreDiagnosticsField) _then) = _$StoreDiagnosticsFieldCopyWithImpl;
@useResult
$Res call({
 String key, String? value
});




}
/// @nodoc
class _$StoreDiagnosticsFieldCopyWithImpl<$Res>
    implements $StoreDiagnosticsFieldCopyWith<$Res> {
  _$StoreDiagnosticsFieldCopyWithImpl(this._self, this._then);

  final StoreDiagnosticsField _self;
  final $Res Function(StoreDiagnosticsField) _then;

/// Create a copy of StoreDiagnosticsField
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? key = null,Object? value = freezed,}) {
  return _then(StoreDiagnosticsField(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,value: freezed == value ? _self.value : value // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [StoreDiagnosticsField].
extension StoreDiagnosticsFieldPatterns on StoreDiagnosticsField {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _StoreDiagnosticsField value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _StoreDiagnosticsField() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _StoreDiagnosticsField value)  $default,){
final _that = this;
switch (_that) {
case _StoreDiagnosticsField():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _StoreDiagnosticsField value)?  $default,){
final _that = this;
switch (_that) {
case _StoreDiagnosticsField() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String key,  String? value)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _StoreDiagnosticsField() when $default != null:
return $default(_that.key,_that.value);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String key,  String? value)  $default,) {final _that = this;
switch (_that) {
case _StoreDiagnosticsField():
return $default(_that.key,_that.value);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String key,  String? value)?  $default,) {final _that = this;
switch (_that) {
case _StoreDiagnosticsField() when $default != null:
return $default(_that.key,_that.value);case _:
  return null;

}
}

}

/// @nodoc


class _StoreDiagnosticsField implements StoreDiagnosticsField {
  const _StoreDiagnosticsField({required this.key, this.value});
  

@override final  String key;
@override final  String? value;

/// Create a copy of StoreDiagnosticsField
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$StoreDiagnosticsFieldCopyWith<_StoreDiagnosticsField> get copyWith => __$StoreDiagnosticsFieldCopyWithImpl<_StoreDiagnosticsField>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _StoreDiagnosticsField&&(identical(other.key, key) || other.key == key)&&(identical(other.value, value) || other.value == value));
}


@override
int get hashCode {
    return Object.hash(runtimeType,key,value);
}

@override
String toString() {
    return 'StoreDiagnosticsField(key: $key, value: $value)';
}


}

/// @nodoc
abstract mixin class _$StoreDiagnosticsFieldCopyWith<$Res> implements $StoreDiagnosticsFieldCopyWith<$Res> {
  factory _$StoreDiagnosticsFieldCopyWith(_StoreDiagnosticsField value, $Res Function(_StoreDiagnosticsField) _then) = __$StoreDiagnosticsFieldCopyWithImpl;
@override @useResult
$Res call({
 String key, String? value
});




}
/// @nodoc
class __$StoreDiagnosticsFieldCopyWithImpl<$Res>
    implements _$StoreDiagnosticsFieldCopyWith<$Res> {
  __$StoreDiagnosticsFieldCopyWithImpl(this._self, this._then);

  final _StoreDiagnosticsField _self;
  final $Res Function(_StoreDiagnosticsField) _then;

/// Create a copy of StoreDiagnosticsField
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? key = null,Object? value = freezed,}) {
  return _then(_StoreDiagnosticsField(
key: null == key ? _self.key : key // ignore: cast_nullable_to_non_nullable
as String,value: freezed == value ? _self.value : value // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc
mixin _$StoreDiagnosticsSection {

 String get name; List<List<StoreDiagnosticsField>> get rows;
/// Create a copy of StoreDiagnosticsSection
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$StoreDiagnosticsSectionCopyWith<StoreDiagnosticsSection> get copyWith => _$StoreDiagnosticsSectionCopyWithImpl<StoreDiagnosticsSection>(this as StoreDiagnosticsSection, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as StoreDiagnosticsSection;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is StoreDiagnosticsSection&&(identical(other.name, _this.name) || other.name == _this.name)&&const DeepCollectionEquality().equals(other.rows, _this.rows));
}


@override
int get hashCode {
  final _this = this as StoreDiagnosticsSection;
  return Object.hash(runtimeType,_this.name,const DeepCollectionEquality().hash(_this.rows));
}

@override
String toString() {
  final _this = this as StoreDiagnosticsSection;
  return 'StoreDiagnosticsSection(name: ${_this.name}, rows: ${_this.rows})';
}


}

/// @nodoc
abstract mixin class $StoreDiagnosticsSectionCopyWith<$Res>  {
  factory $StoreDiagnosticsSectionCopyWith(StoreDiagnosticsSection value, $Res Function(StoreDiagnosticsSection) _then) = _$StoreDiagnosticsSectionCopyWithImpl;
@useResult
$Res call({
 String name, List<List<StoreDiagnosticsField>> rows
});




}
/// @nodoc
class _$StoreDiagnosticsSectionCopyWithImpl<$Res>
    implements $StoreDiagnosticsSectionCopyWith<$Res> {
  _$StoreDiagnosticsSectionCopyWithImpl(this._self, this._then);

  final StoreDiagnosticsSection _self;
  final $Res Function(StoreDiagnosticsSection) _then;

/// Create a copy of StoreDiagnosticsSection
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? name = null,Object? rows = null,}) {
  return _then(StoreDiagnosticsSection(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,rows: null == rows ? _self.rows : rows // ignore: cast_nullable_to_non_nullable
as List<List<StoreDiagnosticsField>>,
  ));
}

}


/// Adds pattern-matching-related methods to [StoreDiagnosticsSection].
extension StoreDiagnosticsSectionPatterns on StoreDiagnosticsSection {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _StoreDiagnosticsSection value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _StoreDiagnosticsSection() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _StoreDiagnosticsSection value)  $default,){
final _that = this;
switch (_that) {
case _StoreDiagnosticsSection():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _StoreDiagnosticsSection value)?  $default,){
final _that = this;
switch (_that) {
case _StoreDiagnosticsSection() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String name,  List<List<StoreDiagnosticsField>> rows)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _StoreDiagnosticsSection() when $default != null:
return $default(_that.name,_that.rows);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String name,  List<List<StoreDiagnosticsField>> rows)  $default,) {final _that = this;
switch (_that) {
case _StoreDiagnosticsSection():
return $default(_that.name,_that.rows);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String name,  List<List<StoreDiagnosticsField>> rows)?  $default,) {final _that = this;
switch (_that) {
case _StoreDiagnosticsSection() when $default != null:
return $default(_that.name,_that.rows);case _:
  return null;

}
}

}

/// @nodoc


class _StoreDiagnosticsSection implements StoreDiagnosticsSection {
  const _StoreDiagnosticsSection({required this.name, required  List<List<StoreDiagnosticsField>> rows}): _rows = rows;
  

@override final  String name;
 final  List<List<StoreDiagnosticsField>> _rows;
@override List<List<StoreDiagnosticsField>> get rows {
  if (_rows is EqualUnmodifiableListView) return _rows;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_rows);
}


/// Create a copy of StoreDiagnosticsSection
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$StoreDiagnosticsSectionCopyWith<_StoreDiagnosticsSection> get copyWith => __$StoreDiagnosticsSectionCopyWithImpl<_StoreDiagnosticsSection>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _StoreDiagnosticsSection&&(identical(other.name, name) || other.name == name)&&const DeepCollectionEquality().equals(other.rows, _rows));
}


@override
int get hashCode {
    return Object.hash(runtimeType,name,const DeepCollectionEquality().hash(_rows));
}

@override
String toString() {
    return 'StoreDiagnosticsSection(name: $name, rows: $rows)';
}


}

/// @nodoc
abstract mixin class _$StoreDiagnosticsSectionCopyWith<$Res> implements $StoreDiagnosticsSectionCopyWith<$Res> {
  factory _$StoreDiagnosticsSectionCopyWith(_StoreDiagnosticsSection value, $Res Function(_StoreDiagnosticsSection) _then) = __$StoreDiagnosticsSectionCopyWithImpl;
@override @useResult
$Res call({
 String name, List<List<StoreDiagnosticsField>> rows
});




}
/// @nodoc
class __$StoreDiagnosticsSectionCopyWithImpl<$Res>
    implements _$StoreDiagnosticsSectionCopyWith<$Res> {
  __$StoreDiagnosticsSectionCopyWithImpl(this._self, this._then);

  final _StoreDiagnosticsSection _self;
  final $Res Function(_StoreDiagnosticsSection) _then;

/// Create a copy of StoreDiagnosticsSection
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? name = null,Object? rows = null,}) {
  return _then(_StoreDiagnosticsSection(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,rows: null == rows ? _self._rows : rows // ignore: cast_nullable_to_non_nullable
as List<List<StoreDiagnosticsField>>,
  ));
}


}

/// @nodoc
mixin _$SyncStatus {

 int get pending; int get failed; bool get online; bool get uploadsAllowed; bool get storageFull; bool get firstCatchUp;
/// Create a copy of SyncStatus
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SyncStatusCopyWith<SyncStatus> get copyWith => _$SyncStatusCopyWithImpl<SyncStatus>(this as SyncStatus, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as SyncStatus;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is SyncStatus&&(identical(other.pending, _this.pending) || other.pending == _this.pending)&&(identical(other.failed, _this.failed) || other.failed == _this.failed)&&(identical(other.online, _this.online) || other.online == _this.online)&&(identical(other.uploadsAllowed, _this.uploadsAllowed) || other.uploadsAllowed == _this.uploadsAllowed)&&(identical(other.storageFull, _this.storageFull) || other.storageFull == _this.storageFull)&&(identical(other.firstCatchUp, _this.firstCatchUp) || other.firstCatchUp == _this.firstCatchUp));
}


@override
int get hashCode {
  final _this = this as SyncStatus;
  return Object.hash(runtimeType,_this.pending,_this.failed,_this.online,_this.uploadsAllowed,_this.storageFull,_this.firstCatchUp);
}

@override
String toString() {
  final _this = this as SyncStatus;
  return 'SyncStatus(pending: ${_this.pending}, failed: ${_this.failed}, online: ${_this.online}, uploadsAllowed: ${_this.uploadsAllowed}, storageFull: ${_this.storageFull}, firstCatchUp: ${_this.firstCatchUp})';
}


}

/// @nodoc
abstract mixin class $SyncStatusCopyWith<$Res>  {
  factory $SyncStatusCopyWith(SyncStatus value, $Res Function(SyncStatus) _then) = _$SyncStatusCopyWithImpl;
@useResult
$Res call({
 int pending, int failed, bool online, bool uploadsAllowed, bool storageFull, bool firstCatchUp
});




}
/// @nodoc
class _$SyncStatusCopyWithImpl<$Res>
    implements $SyncStatusCopyWith<$Res> {
  _$SyncStatusCopyWithImpl(this._self, this._then);

  final SyncStatus _self;
  final $Res Function(SyncStatus) _then;

/// Create a copy of SyncStatus
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? pending = null,Object? failed = null,Object? online = null,Object? uploadsAllowed = null,Object? storageFull = null,Object? firstCatchUp = null,}) {
  return _then(SyncStatus(
pending: null == pending ? _self.pending : pending // ignore: cast_nullable_to_non_nullable
as int,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as int,online: null == online ? _self.online : online // ignore: cast_nullable_to_non_nullable
as bool,uploadsAllowed: null == uploadsAllowed ? _self.uploadsAllowed : uploadsAllowed // ignore: cast_nullable_to_non_nullable
as bool,storageFull: null == storageFull ? _self.storageFull : storageFull // ignore: cast_nullable_to_non_nullable
as bool,firstCatchUp: null == firstCatchUp ? _self.firstCatchUp : firstCatchUp // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [SyncStatus].
extension SyncStatusPatterns on SyncStatus {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _SyncStatus value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _SyncStatus() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _SyncStatus value)  $default,){
final _that = this;
switch (_that) {
case _SyncStatus():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _SyncStatus value)?  $default,){
final _that = this;
switch (_that) {
case _SyncStatus() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( int pending,  int failed,  bool online,  bool uploadsAllowed,  bool storageFull,  bool firstCatchUp)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _SyncStatus() when $default != null:
return $default(_that.pending,_that.failed,_that.online,_that.uploadsAllowed,_that.storageFull,_that.firstCatchUp);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( int pending,  int failed,  bool online,  bool uploadsAllowed,  bool storageFull,  bool firstCatchUp)  $default,) {final _that = this;
switch (_that) {
case _SyncStatus():
return $default(_that.pending,_that.failed,_that.online,_that.uploadsAllowed,_that.storageFull,_that.firstCatchUp);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( int pending,  int failed,  bool online,  bool uploadsAllowed,  bool storageFull,  bool firstCatchUp)?  $default,) {final _that = this;
switch (_that) {
case _SyncStatus() when $default != null:
return $default(_that.pending,_that.failed,_that.online,_that.uploadsAllowed,_that.storageFull,_that.firstCatchUp);case _:
  return null;

}
}

}

/// @nodoc


class _SyncStatus implements SyncStatus {
  const _SyncStatus({required this.pending, required this.failed, required this.online, required this.uploadsAllowed, required this.storageFull, required this.firstCatchUp});
  

@override final  int pending;
@override final  int failed;
@override final  bool online;
@override final  bool uploadsAllowed;
@override final  bool storageFull;
@override final  bool firstCatchUp;

/// Create a copy of SyncStatus
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$SyncStatusCopyWith<_SyncStatus> get copyWith => __$SyncStatusCopyWithImpl<_SyncStatus>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _SyncStatus&&(identical(other.pending, pending) || other.pending == pending)&&(identical(other.failed, failed) || other.failed == failed)&&(identical(other.online, online) || other.online == online)&&(identical(other.uploadsAllowed, uploadsAllowed) || other.uploadsAllowed == uploadsAllowed)&&(identical(other.storageFull, storageFull) || other.storageFull == storageFull)&&(identical(other.firstCatchUp, firstCatchUp) || other.firstCatchUp == firstCatchUp));
}


@override
int get hashCode {
    return Object.hash(runtimeType,pending,failed,online,uploadsAllowed,storageFull,firstCatchUp);
}

@override
String toString() {
    return 'SyncStatus(pending: $pending, failed: $failed, online: $online, uploadsAllowed: $uploadsAllowed, storageFull: $storageFull, firstCatchUp: $firstCatchUp)';
}


}

/// @nodoc
abstract mixin class _$SyncStatusCopyWith<$Res> implements $SyncStatusCopyWith<$Res> {
  factory _$SyncStatusCopyWith(_SyncStatus value, $Res Function(_SyncStatus) _then) = __$SyncStatusCopyWithImpl;
@override @useResult
$Res call({
 int pending, int failed, bool online, bool uploadsAllowed, bool storageFull, bool firstCatchUp
});




}
/// @nodoc
class __$SyncStatusCopyWithImpl<$Res>
    implements _$SyncStatusCopyWith<$Res> {
  __$SyncStatusCopyWithImpl(this._self, this._then);

  final _SyncStatus _self;
  final $Res Function(_SyncStatus) _then;

/// Create a copy of SyncStatus
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? pending = null,Object? failed = null,Object? online = null,Object? uploadsAllowed = null,Object? storageFull = null,Object? firstCatchUp = null,}) {
  return _then(_SyncStatus(
pending: null == pending ? _self.pending : pending // ignore: cast_nullable_to_non_nullable
as int,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as int,online: null == online ? _self.online : online // ignore: cast_nullable_to_non_nullable
as bool,uploadsAllowed: null == uploadsAllowed ? _self.uploadsAllowed : uploadsAllowed // ignore: cast_nullable_to_non_nullable
as bool,storageFull: null == storageFull ? _self.storageFull : storageFull // ignore: cast_nullable_to_non_nullable
as bool,firstCatchUp: null == firstCatchUp ? _self.firstCatchUp : firstCatchUp // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$TakeoutSize {

 PlatformInt64 get bytes; PlatformInt64? get storageLeft;
/// Create a copy of TakeoutSize
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$TakeoutSizeCopyWith<TakeoutSize> get copyWith => _$TakeoutSizeCopyWithImpl<TakeoutSize>(this as TakeoutSize, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as TakeoutSize;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is TakeoutSize&&(identical(other.bytes, _this.bytes) || other.bytes == _this.bytes)&&(identical(other.storageLeft, _this.storageLeft) || other.storageLeft == _this.storageLeft));
}


@override
int get hashCode {
  final _this = this as TakeoutSize;
  return Object.hash(runtimeType,_this.bytes,_this.storageLeft);
}

@override
String toString() {
  final _this = this as TakeoutSize;
  return 'TakeoutSize(bytes: ${_this.bytes}, storageLeft: ${_this.storageLeft})';
}


}

/// @nodoc
abstract mixin class $TakeoutSizeCopyWith<$Res>  {
  factory $TakeoutSizeCopyWith(TakeoutSize value, $Res Function(TakeoutSize) _then) = _$TakeoutSizeCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 bytes, PlatformInt64? storageLeft
});




}
/// @nodoc
class _$TakeoutSizeCopyWithImpl<$Res>
    implements $TakeoutSizeCopyWith<$Res> {
  _$TakeoutSizeCopyWithImpl(this._self, this._then);

  final TakeoutSize _self;
  final $Res Function(TakeoutSize) _then;

/// Create a copy of TakeoutSize
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? bytes = null,Object? storageLeft = freezed,}) {
  return _then(TakeoutSize(
bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,storageLeft: freezed == storageLeft ? _self.storageLeft : storageLeft // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}

}


/// Adds pattern-matching-related methods to [TakeoutSize].
extension TakeoutSizePatterns on TakeoutSize {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _TakeoutSize value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _TakeoutSize() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _TakeoutSize value)  $default,){
final _that = this;
switch (_that) {
case _TakeoutSize():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _TakeoutSize value)?  $default,){
final _that = this;
switch (_that) {
case _TakeoutSize() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 bytes,  PlatformInt64? storageLeft)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _TakeoutSize() when $default != null:
return $default(_that.bytes,_that.storageLeft);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 bytes,  PlatformInt64? storageLeft)  $default,) {final _that = this;
switch (_that) {
case _TakeoutSize():
return $default(_that.bytes,_that.storageLeft);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 bytes,  PlatformInt64? storageLeft)?  $default,) {final _that = this;
switch (_that) {
case _TakeoutSize() when $default != null:
return $default(_that.bytes,_that.storageLeft);case _:
  return null;

}
}

}

/// @nodoc


class _TakeoutSize implements TakeoutSize {
  const _TakeoutSize({required this.bytes, this.storageLeft});
  

@override final  PlatformInt64 bytes;
@override final  PlatformInt64? storageLeft;

/// Create a copy of TakeoutSize
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$TakeoutSizeCopyWith<_TakeoutSize> get copyWith => __$TakeoutSizeCopyWithImpl<_TakeoutSize>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _TakeoutSize&&(identical(other.bytes, bytes) || other.bytes == bytes)&&(identical(other.storageLeft, storageLeft) || other.storageLeft == storageLeft));
}


@override
int get hashCode {
    return Object.hash(runtimeType,bytes,storageLeft);
}

@override
String toString() {
    return 'TakeoutSize(bytes: $bytes, storageLeft: $storageLeft)';
}


}

/// @nodoc
abstract mixin class _$TakeoutSizeCopyWith<$Res> implements $TakeoutSizeCopyWith<$Res> {
  factory _$TakeoutSizeCopyWith(_TakeoutSize value, $Res Function(_TakeoutSize) _then) = __$TakeoutSizeCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 bytes, PlatformInt64? storageLeft
});




}
/// @nodoc
class __$TakeoutSizeCopyWithImpl<$Res>
    implements _$TakeoutSizeCopyWith<$Res> {
  __$TakeoutSizeCopyWithImpl(this._self, this._then);

  final _TakeoutSize _self;
  final $Res Function(_TakeoutSize) _then;

/// Create a copy of TakeoutSize
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? bytes = null,Object? storageLeft = freezed,}) {
  return _then(_TakeoutSize(
bytes: null == bytes ? _self.bytes : bytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,storageLeft: freezed == storageLeft ? _self.storageLeft : storageLeft // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,
  ));
}


}

/// @nodoc
mixin _$TripInfo {

 PlatformInt64 get firstDay; PlatformInt64 get lastDay; String get title; String get dates; PlatformInt64 get year; PlatformInt64 get photos; PhotoInfo? get cover;
/// Create a copy of TripInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$TripInfoCopyWith<TripInfo> get copyWith => _$TripInfoCopyWithImpl<TripInfo>(this as TripInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as TripInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is TripInfo&&(identical(other.firstDay, _this.firstDay) || other.firstDay == _this.firstDay)&&(identical(other.lastDay, _this.lastDay) || other.lastDay == _this.lastDay)&&(identical(other.title, _this.title) || other.title == _this.title)&&(identical(other.dates, _this.dates) || other.dates == _this.dates)&&(identical(other.year, _this.year) || other.year == _this.year)&&(identical(other.photos, _this.photos) || other.photos == _this.photos)&&(identical(other.cover, _this.cover) || other.cover == _this.cover));
}


@override
int get hashCode {
  final _this = this as TripInfo;
  return Object.hash(runtimeType,_this.firstDay,_this.lastDay,_this.title,_this.dates,_this.year,_this.photos,_this.cover);
}

@override
String toString() {
  final _this = this as TripInfo;
  return 'TripInfo(firstDay: ${_this.firstDay}, lastDay: ${_this.lastDay}, title: ${_this.title}, dates: ${_this.dates}, year: ${_this.year}, photos: ${_this.photos}, cover: ${_this.cover})';
}


}

/// @nodoc
abstract mixin class $TripInfoCopyWith<$Res>  {
  factory $TripInfoCopyWith(TripInfo value, $Res Function(TripInfo) _then) = _$TripInfoCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 firstDay, PlatformInt64 lastDay, String title, String dates, PlatformInt64 year, PlatformInt64 photos, PhotoInfo? cover
});


$PhotoInfoCopyWith<$Res>? get cover;

}
/// @nodoc
class _$TripInfoCopyWithImpl<$Res>
    implements $TripInfoCopyWith<$Res> {
  _$TripInfoCopyWithImpl(this._self, this._then);

  final TripInfo _self;
  final $Res Function(TripInfo) _then;

/// Create a copy of TripInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? firstDay = null,Object? lastDay = null,Object? title = null,Object? dates = null,Object? year = null,Object? photos = null,Object? cover = freezed,}) {
  return _then(TripInfo(
firstDay: null == firstDay ? _self.firstDay : firstDay // ignore: cast_nullable_to_non_nullable
as PlatformInt64,lastDay: null == lastDay ? _self.lastDay : lastDay // ignore: cast_nullable_to_non_nullable
as PlatformInt64,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,dates: null == dates ? _self.dates : dates // ignore: cast_nullable_to_non_nullable
as String,year: null == year ? _self.year : year // ignore: cast_nullable_to_non_nullable
as PlatformInt64,photos: null == photos ? _self.photos : photos // ignore: cast_nullable_to_non_nullable
as PlatformInt64,cover: freezed == cover ? _self.cover : cover // ignore: cast_nullable_to_non_nullable
as PhotoInfo?,
  ));
}
/// Create a copy of TripInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$PhotoInfoCopyWith<$Res>? get cover {
    if (_self.cover == null) {
    return null;
  }

  return $PhotoInfoCopyWith<$Res>(_self.cover!, (value) {
    return _then(_self.copyWith(cover: value));
  });
}
}


/// Adds pattern-matching-related methods to [TripInfo].
extension TripInfoPatterns on TripInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _TripInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _TripInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _TripInfo value)  $default,){
final _that = this;
switch (_that) {
case _TripInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _TripInfo value)?  $default,){
final _that = this;
switch (_that) {
case _TripInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 firstDay,  PlatformInt64 lastDay,  String title,  String dates,  PlatformInt64 year,  PlatformInt64 photos,  PhotoInfo? cover)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _TripInfo() when $default != null:
return $default(_that.firstDay,_that.lastDay,_that.title,_that.dates,_that.year,_that.photos,_that.cover);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 firstDay,  PlatformInt64 lastDay,  String title,  String dates,  PlatformInt64 year,  PlatformInt64 photos,  PhotoInfo? cover)  $default,) {final _that = this;
switch (_that) {
case _TripInfo():
return $default(_that.firstDay,_that.lastDay,_that.title,_that.dates,_that.year,_that.photos,_that.cover);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 firstDay,  PlatformInt64 lastDay,  String title,  String dates,  PlatformInt64 year,  PlatformInt64 photos,  PhotoInfo? cover)?  $default,) {final _that = this;
switch (_that) {
case _TripInfo() when $default != null:
return $default(_that.firstDay,_that.lastDay,_that.title,_that.dates,_that.year,_that.photos,_that.cover);case _:
  return null;

}
}

}

/// @nodoc


class _TripInfo implements TripInfo {
  const _TripInfo({required this.firstDay, required this.lastDay, required this.title, required this.dates, required this.year, required this.photos, this.cover});
  

@override final  PlatformInt64 firstDay;
@override final  PlatformInt64 lastDay;
@override final  String title;
@override final  String dates;
@override final  PlatformInt64 year;
@override final  PlatformInt64 photos;
@override final  PhotoInfo? cover;

/// Create a copy of TripInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$TripInfoCopyWith<_TripInfo> get copyWith => __$TripInfoCopyWithImpl<_TripInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _TripInfo&&(identical(other.firstDay, firstDay) || other.firstDay == firstDay)&&(identical(other.lastDay, lastDay) || other.lastDay == lastDay)&&(identical(other.title, title) || other.title == title)&&(identical(other.dates, dates) || other.dates == dates)&&(identical(other.year, year) || other.year == year)&&(identical(other.photos, photos) || other.photos == photos)&&(identical(other.cover, cover) || other.cover == cover));
}


@override
int get hashCode {
    return Object.hash(runtimeType,firstDay,lastDay,title,dates,year,photos,cover);
}

@override
String toString() {
    return 'TripInfo(firstDay: $firstDay, lastDay: $lastDay, title: $title, dates: $dates, year: $year, photos: $photos, cover: $cover)';
}


}

/// @nodoc
abstract mixin class _$TripInfoCopyWith<$Res> implements $TripInfoCopyWith<$Res> {
  factory _$TripInfoCopyWith(_TripInfo value, $Res Function(_TripInfo) _then) = __$TripInfoCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 firstDay, PlatformInt64 lastDay, String title, String dates, PlatformInt64 year, PlatformInt64 photos, PhotoInfo? cover
});


@override $PhotoInfoCopyWith<$Res>? get cover;

}
/// @nodoc
class __$TripInfoCopyWithImpl<$Res>
    implements _$TripInfoCopyWith<$Res> {
  __$TripInfoCopyWithImpl(this._self, this._then);

  final _TripInfo _self;
  final $Res Function(_TripInfo) _then;

/// Create a copy of TripInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? firstDay = null,Object? lastDay = null,Object? title = null,Object? dates = null,Object? year = null,Object? photos = null,Object? cover = freezed,}) {
  return _then(_TripInfo(
firstDay: null == firstDay ? _self.firstDay : firstDay // ignore: cast_nullable_to_non_nullable
as PlatformInt64,lastDay: null == lastDay ? _self.lastDay : lastDay // ignore: cast_nullable_to_non_nullable
as PlatformInt64,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,dates: null == dates ? _self.dates : dates // ignore: cast_nullable_to_non_nullable
as String,year: null == year ? _self.year : year // ignore: cast_nullable_to_non_nullable
as PlatformInt64,photos: null == photos ? _self.photos : photos // ignore: cast_nullable_to_non_nullable
as PlatformInt64,cover: freezed == cover ? _self.cover : cover // ignore: cast_nullable_to_non_nullable
as PhotoInfo?,
  ));
}

/// Create a copy of TripInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$PhotoInfoCopyWith<$Res>? get cover {
    if (_self.cover == null) {
    return null;
  }

  return $PhotoInfoCopyWith<$Res>(_self.cover!, (value) {
    return _then(_self.copyWith(cover: value));
  });
}
}

/// @nodoc
mixin _$UploadShortfall {

 PlatformInt64 get files; PlatformInt64 get needed; PlatformInt64 get left; PlatformInt64 get used; PlatformInt64 get limit;
/// Create a copy of UploadShortfall
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$UploadShortfallCopyWith<UploadShortfall> get copyWith => _$UploadShortfallCopyWithImpl<UploadShortfall>(this as UploadShortfall, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as UploadShortfall;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is UploadShortfall&&(identical(other.files, _this.files) || other.files == _this.files)&&(identical(other.needed, _this.needed) || other.needed == _this.needed)&&(identical(other.left, _this.left) || other.left == _this.left)&&(identical(other.used, _this.used) || other.used == _this.used)&&(identical(other.limit, _this.limit) || other.limit == _this.limit));
}


@override
int get hashCode {
  final _this = this as UploadShortfall;
  return Object.hash(runtimeType,_this.files,_this.needed,_this.left,_this.used,_this.limit);
}

@override
String toString() {
  final _this = this as UploadShortfall;
  return 'UploadShortfall(files: ${_this.files}, needed: ${_this.needed}, left: ${_this.left}, used: ${_this.used}, limit: ${_this.limit})';
}


}

/// @nodoc
abstract mixin class $UploadShortfallCopyWith<$Res>  {
  factory $UploadShortfallCopyWith(UploadShortfall value, $Res Function(UploadShortfall) _then) = _$UploadShortfallCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 files, PlatformInt64 needed, PlatformInt64 left, PlatformInt64 used, PlatformInt64 limit
});




}
/// @nodoc
class _$UploadShortfallCopyWithImpl<$Res>
    implements $UploadShortfallCopyWith<$Res> {
  _$UploadShortfallCopyWithImpl(this._self, this._then);

  final UploadShortfall _self;
  final $Res Function(UploadShortfall) _then;

/// Create a copy of UploadShortfall
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? files = null,Object? needed = null,Object? left = null,Object? used = null,Object? limit = null,}) {
  return _then(UploadShortfall(
files: null == files ? _self.files : files // ignore: cast_nullable_to_non_nullable
as PlatformInt64,needed: null == needed ? _self.needed : needed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,left: null == left ? _self.left : left // ignore: cast_nullable_to_non_nullable
as PlatformInt64,used: null == used ? _self.used : used // ignore: cast_nullable_to_non_nullable
as PlatformInt64,limit: null == limit ? _self.limit : limit // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}

}


/// Adds pattern-matching-related methods to [UploadShortfall].
extension UploadShortfallPatterns on UploadShortfall {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _UploadShortfall value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _UploadShortfall() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _UploadShortfall value)  $default,){
final _that = this;
switch (_that) {
case _UploadShortfall():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _UploadShortfall value)?  $default,){
final _that = this;
switch (_that) {
case _UploadShortfall() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 files,  PlatformInt64 needed,  PlatformInt64 left,  PlatformInt64 used,  PlatformInt64 limit)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _UploadShortfall() when $default != null:
return $default(_that.files,_that.needed,_that.left,_that.used,_that.limit);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 files,  PlatformInt64 needed,  PlatformInt64 left,  PlatformInt64 used,  PlatformInt64 limit)  $default,) {final _that = this;
switch (_that) {
case _UploadShortfall():
return $default(_that.files,_that.needed,_that.left,_that.used,_that.limit);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 files,  PlatformInt64 needed,  PlatformInt64 left,  PlatformInt64 used,  PlatformInt64 limit)?  $default,) {final _that = this;
switch (_that) {
case _UploadShortfall() when $default != null:
return $default(_that.files,_that.needed,_that.left,_that.used,_that.limit);case _:
  return null;

}
}

}

/// @nodoc


class _UploadShortfall implements UploadShortfall {
  const _UploadShortfall({required this.files, required this.needed, required this.left, required this.used, required this.limit});
  

@override final  PlatformInt64 files;
@override final  PlatformInt64 needed;
@override final  PlatformInt64 left;
@override final  PlatformInt64 used;
@override final  PlatformInt64 limit;

/// Create a copy of UploadShortfall
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$UploadShortfallCopyWith<_UploadShortfall> get copyWith => __$UploadShortfallCopyWithImpl<_UploadShortfall>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _UploadShortfall&&(identical(other.files, files) || other.files == files)&&(identical(other.needed, needed) || other.needed == needed)&&(identical(other.left, left) || other.left == left)&&(identical(other.used, used) || other.used == used)&&(identical(other.limit, limit) || other.limit == limit));
}


@override
int get hashCode {
    return Object.hash(runtimeType,files,needed,left,used,limit);
}

@override
String toString() {
    return 'UploadShortfall(files: $files, needed: $needed, left: $left, used: $used, limit: $limit)';
}


}

/// @nodoc
abstract mixin class _$UploadShortfallCopyWith<$Res> implements $UploadShortfallCopyWith<$Res> {
  factory _$UploadShortfallCopyWith(_UploadShortfall value, $Res Function(_UploadShortfall) _then) = __$UploadShortfallCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 files, PlatformInt64 needed, PlatformInt64 left, PlatformInt64 used, PlatformInt64 limit
});




}
/// @nodoc
class __$UploadShortfallCopyWithImpl<$Res>
    implements _$UploadShortfallCopyWith<$Res> {
  __$UploadShortfallCopyWithImpl(this._self, this._then);

  final _UploadShortfall _self;
  final $Res Function(_UploadShortfall) _then;

/// Create a copy of UploadShortfall
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? files = null,Object? needed = null,Object? left = null,Object? used = null,Object? limit = null,}) {
  return _then(_UploadShortfall(
files: null == files ? _self.files : files // ignore: cast_nullable_to_non_nullable
as PlatformInt64,needed: null == needed ? _self.needed : needed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,left: null == left ? _self.left : left // ignore: cast_nullable_to_non_nullable
as PlatformInt64,used: null == used ? _self.used : used // ignore: cast_nullable_to_non_nullable
as PlatformInt64,limit: null == limit ? _self.limit : limit // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc
mixin _$VersionChangeInfo {

 String get path; String get shownPath; String get kind; VersionEntryInfo? get old; VersionEntryInfo? get new_; String? get thumbnail;
/// Create a copy of VersionChangeInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$VersionChangeInfoCopyWith<VersionChangeInfo> get copyWith => _$VersionChangeInfoCopyWithImpl<VersionChangeInfo>(this as VersionChangeInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as VersionChangeInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is VersionChangeInfo&&(identical(other.path, _this.path) || other.path == _this.path)&&(identical(other.shownPath, _this.shownPath) || other.shownPath == _this.shownPath)&&(identical(other.kind, _this.kind) || other.kind == _this.kind)&&(identical(other.old, _this.old) || other.old == _this.old)&&(identical(other.new_, _this.new_) || other.new_ == _this.new_)&&(identical(other.thumbnail, _this.thumbnail) || other.thumbnail == _this.thumbnail));
}


@override
int get hashCode {
  final _this = this as VersionChangeInfo;
  return Object.hash(runtimeType,_this.path,_this.shownPath,_this.kind,_this.old,_this.new_,_this.thumbnail);
}

@override
String toString() {
  final _this = this as VersionChangeInfo;
  return 'VersionChangeInfo(path: ${_this.path}, shownPath: ${_this.shownPath}, kind: ${_this.kind}, old: ${_this.old}, new_: ${_this.new_}, thumbnail: ${_this.thumbnail})';
}


}

/// @nodoc
abstract mixin class $VersionChangeInfoCopyWith<$Res>  {
  factory $VersionChangeInfoCopyWith(VersionChangeInfo value, $Res Function(VersionChangeInfo) _then) = _$VersionChangeInfoCopyWithImpl;
@useResult
$Res call({
 String path, String shownPath, String kind, VersionEntryInfo? old, VersionEntryInfo? new_, String? thumbnail
});


$VersionEntryInfoCopyWith<$Res>? get old;$VersionEntryInfoCopyWith<$Res>? get new_;

}
/// @nodoc
class _$VersionChangeInfoCopyWithImpl<$Res>
    implements $VersionChangeInfoCopyWith<$Res> {
  _$VersionChangeInfoCopyWithImpl(this._self, this._then);

  final VersionChangeInfo _self;
  final $Res Function(VersionChangeInfo) _then;

/// Create a copy of VersionChangeInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? path = null,Object? shownPath = null,Object? kind = null,Object? old = freezed,Object? new_ = freezed,Object? thumbnail = freezed,}) {
  return _then(VersionChangeInfo(
path: null == path ? _self.path : path // ignore: cast_nullable_to_non_nullable
as String,shownPath: null == shownPath ? _self.shownPath : shownPath // ignore: cast_nullable_to_non_nullable
as String,kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,old: freezed == old ? _self.old : old // ignore: cast_nullable_to_non_nullable
as VersionEntryInfo?,new_: freezed == new_ ? _self.new_ : new_ // ignore: cast_nullable_to_non_nullable
as VersionEntryInfo?,thumbnail: freezed == thumbnail ? _self.thumbnail : thumbnail // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}
/// Create a copy of VersionChangeInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$VersionEntryInfoCopyWith<$Res>? get old {
    if (_self.old == null) {
    return null;
  }

  return $VersionEntryInfoCopyWith<$Res>(_self.old!, (value) {
    return _then(_self.copyWith(old: value));
  });
}/// Create a copy of VersionChangeInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$VersionEntryInfoCopyWith<$Res>? get new_ {
    if (_self.new_ == null) {
    return null;
  }

  return $VersionEntryInfoCopyWith<$Res>(_self.new_!, (value) {
    return _then(_self.copyWith(new_: value));
  });
}
}


/// Adds pattern-matching-related methods to [VersionChangeInfo].
extension VersionChangeInfoPatterns on VersionChangeInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _VersionChangeInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _VersionChangeInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _VersionChangeInfo value)  $default,){
final _that = this;
switch (_that) {
case _VersionChangeInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _VersionChangeInfo value)?  $default,){
final _that = this;
switch (_that) {
case _VersionChangeInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String path,  String shownPath,  String kind,  VersionEntryInfo? old,  VersionEntryInfo? new_,  String? thumbnail)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _VersionChangeInfo() when $default != null:
return $default(_that.path,_that.shownPath,_that.kind,_that.old,_that.new_,_that.thumbnail);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String path,  String shownPath,  String kind,  VersionEntryInfo? old,  VersionEntryInfo? new_,  String? thumbnail)  $default,) {final _that = this;
switch (_that) {
case _VersionChangeInfo():
return $default(_that.path,_that.shownPath,_that.kind,_that.old,_that.new_,_that.thumbnail);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String path,  String shownPath,  String kind,  VersionEntryInfo? old,  VersionEntryInfo? new_,  String? thumbnail)?  $default,) {final _that = this;
switch (_that) {
case _VersionChangeInfo() when $default != null:
return $default(_that.path,_that.shownPath,_that.kind,_that.old,_that.new_,_that.thumbnail);case _:
  return null;

}
}

}

/// @nodoc


class _VersionChangeInfo implements VersionChangeInfo {
  const _VersionChangeInfo({required this.path, required this.shownPath, required this.kind, this.old, this.new_, this.thumbnail});
  

@override final  String path;
@override final  String shownPath;
@override final  String kind;
@override final  VersionEntryInfo? old;
@override final  VersionEntryInfo? new_;
@override final  String? thumbnail;

/// Create a copy of VersionChangeInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$VersionChangeInfoCopyWith<_VersionChangeInfo> get copyWith => __$VersionChangeInfoCopyWithImpl<_VersionChangeInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _VersionChangeInfo&&(identical(other.path, path) || other.path == path)&&(identical(other.shownPath, shownPath) || other.shownPath == shownPath)&&(identical(other.kind, kind) || other.kind == kind)&&(identical(other.old, old) || other.old == old)&&(identical(other.new_, new_) || other.new_ == new_)&&(identical(other.thumbnail, thumbnail) || other.thumbnail == thumbnail));
}


@override
int get hashCode {
    return Object.hash(runtimeType,path,shownPath,kind,old,new_,thumbnail);
}

@override
String toString() {
    return 'VersionChangeInfo(path: $path, shownPath: $shownPath, kind: $kind, old: $old, new_: $new_, thumbnail: $thumbnail)';
}


}

/// @nodoc
abstract mixin class _$VersionChangeInfoCopyWith<$Res> implements $VersionChangeInfoCopyWith<$Res> {
  factory _$VersionChangeInfoCopyWith(_VersionChangeInfo value, $Res Function(_VersionChangeInfo) _then) = __$VersionChangeInfoCopyWithImpl;
@override @useResult
$Res call({
 String path, String shownPath, String kind, VersionEntryInfo? old, VersionEntryInfo? new_, String? thumbnail
});


@override $VersionEntryInfoCopyWith<$Res>? get old;@override $VersionEntryInfoCopyWith<$Res>? get new_;

}
/// @nodoc
class __$VersionChangeInfoCopyWithImpl<$Res>
    implements _$VersionChangeInfoCopyWith<$Res> {
  __$VersionChangeInfoCopyWithImpl(this._self, this._then);

  final _VersionChangeInfo _self;
  final $Res Function(_VersionChangeInfo) _then;

/// Create a copy of VersionChangeInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? path = null,Object? shownPath = null,Object? kind = null,Object? old = freezed,Object? new_ = freezed,Object? thumbnail = freezed,}) {
  return _then(_VersionChangeInfo(
path: null == path ? _self.path : path // ignore: cast_nullable_to_non_nullable
as String,shownPath: null == shownPath ? _self.shownPath : shownPath // ignore: cast_nullable_to_non_nullable
as String,kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as String,old: freezed == old ? _self.old : old // ignore: cast_nullable_to_non_nullable
as VersionEntryInfo?,new_: freezed == new_ ? _self.new_ : new_ // ignore: cast_nullable_to_non_nullable
as VersionEntryInfo?,thumbnail: freezed == thumbnail ? _self.thumbnail : thumbnail // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

/// Create a copy of VersionChangeInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$VersionEntryInfoCopyWith<$Res>? get old {
    if (_self.old == null) {
    return null;
  }

  return $VersionEntryInfoCopyWith<$Res>(_self.old!, (value) {
    return _then(_self.copyWith(old: value));
  });
}/// Create a copy of VersionChangeInfo
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$VersionEntryInfoCopyWith<$Res>? get new_ {
    if (_self.new_ == null) {
    return null;
  }

  return $VersionEntryInfoCopyWith<$Res>(_self.new_!, (value) {
    return _then(_self.copyWith(new_: value));
  });
}
}

/// @nodoc
mixin _$VersionEntryInfo {

 String get name; bool get isDir; PlatformInt64? get size; String get hash; bool get purged;
/// Create a copy of VersionEntryInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$VersionEntryInfoCopyWith<VersionEntryInfo> get copyWith => _$VersionEntryInfoCopyWithImpl<VersionEntryInfo>(this as VersionEntryInfo, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as VersionEntryInfo;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is VersionEntryInfo&&(identical(other.name, _this.name) || other.name == _this.name)&&(identical(other.isDir, _this.isDir) || other.isDir == _this.isDir)&&(identical(other.size, _this.size) || other.size == _this.size)&&(identical(other.hash, _this.hash) || other.hash == _this.hash)&&(identical(other.purged, _this.purged) || other.purged == _this.purged));
}


@override
int get hashCode {
  final _this = this as VersionEntryInfo;
  return Object.hash(runtimeType,_this.name,_this.isDir,_this.size,_this.hash,_this.purged);
}

@override
String toString() {
  final _this = this as VersionEntryInfo;
  return 'VersionEntryInfo(name: ${_this.name}, isDir: ${_this.isDir}, size: ${_this.size}, hash: ${_this.hash}, purged: ${_this.purged})';
}


}

/// @nodoc
abstract mixin class $VersionEntryInfoCopyWith<$Res>  {
  factory $VersionEntryInfoCopyWith(VersionEntryInfo value, $Res Function(VersionEntryInfo) _then) = _$VersionEntryInfoCopyWithImpl;
@useResult
$Res call({
 String name, bool isDir, PlatformInt64? size, String hash, bool purged
});




}
/// @nodoc
class _$VersionEntryInfoCopyWithImpl<$Res>
    implements $VersionEntryInfoCopyWith<$Res> {
  _$VersionEntryInfoCopyWithImpl(this._self, this._then);

  final VersionEntryInfo _self;
  final $Res Function(VersionEntryInfo) _then;

/// Create a copy of VersionEntryInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? name = null,Object? isDir = null,Object? size = freezed,Object? hash = null,Object? purged = null,}) {
  return _then(VersionEntryInfo(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,isDir: null == isDir ? _self.isDir : isDir // ignore: cast_nullable_to_non_nullable
as bool,size: freezed == size ? _self.size : size // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,hash: null == hash ? _self.hash : hash // ignore: cast_nullable_to_non_nullable
as String,purged: null == purged ? _self.purged : purged // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [VersionEntryInfo].
extension VersionEntryInfoPatterns on VersionEntryInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _VersionEntryInfo value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _VersionEntryInfo() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _VersionEntryInfo value)  $default,){
final _that = this;
switch (_that) {
case _VersionEntryInfo():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _VersionEntryInfo value)?  $default,){
final _that = this;
switch (_that) {
case _VersionEntryInfo() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String name,  bool isDir,  PlatformInt64? size,  String hash,  bool purged)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _VersionEntryInfo() when $default != null:
return $default(_that.name,_that.isDir,_that.size,_that.hash,_that.purged);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String name,  bool isDir,  PlatformInt64? size,  String hash,  bool purged)  $default,) {final _that = this;
switch (_that) {
case _VersionEntryInfo():
return $default(_that.name,_that.isDir,_that.size,_that.hash,_that.purged);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String name,  bool isDir,  PlatformInt64? size,  String hash,  bool purged)?  $default,) {final _that = this;
switch (_that) {
case _VersionEntryInfo() when $default != null:
return $default(_that.name,_that.isDir,_that.size,_that.hash,_that.purged);case _:
  return null;

}
}

}

/// @nodoc


class _VersionEntryInfo implements VersionEntryInfo {
  const _VersionEntryInfo({required this.name, required this.isDir, this.size, required this.hash, required this.purged});
  

@override final  String name;
@override final  bool isDir;
@override final  PlatformInt64? size;
@override final  String hash;
@override final  bool purged;

/// Create a copy of VersionEntryInfo
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$VersionEntryInfoCopyWith<_VersionEntryInfo> get copyWith => __$VersionEntryInfoCopyWithImpl<_VersionEntryInfo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _VersionEntryInfo&&(identical(other.name, name) || other.name == name)&&(identical(other.isDir, isDir) || other.isDir == isDir)&&(identical(other.size, size) || other.size == size)&&(identical(other.hash, hash) || other.hash == hash)&&(identical(other.purged, purged) || other.purged == purged));
}


@override
int get hashCode {
    return Object.hash(runtimeType,name,isDir,size,hash,purged);
}

@override
String toString() {
    return 'VersionEntryInfo(name: $name, isDir: $isDir, size: $size, hash: $hash, purged: $purged)';
}


}

/// @nodoc
abstract mixin class _$VersionEntryInfoCopyWith<$Res> implements $VersionEntryInfoCopyWith<$Res> {
  factory _$VersionEntryInfoCopyWith(_VersionEntryInfo value, $Res Function(_VersionEntryInfo) _then) = __$VersionEntryInfoCopyWithImpl;
@override @useResult
$Res call({
 String name, bool isDir, PlatformInt64? size, String hash, bool purged
});




}
/// @nodoc
class __$VersionEntryInfoCopyWithImpl<$Res>
    implements _$VersionEntryInfoCopyWith<$Res> {
  __$VersionEntryInfoCopyWithImpl(this._self, this._then);

  final _VersionEntryInfo _self;
  final $Res Function(_VersionEntryInfo) _then;

/// Create a copy of VersionEntryInfo
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? name = null,Object? isDir = null,Object? size = freezed,Object? hash = null,Object? purged = null,}) {
  return _then(_VersionEntryInfo(
name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,isDir: null == isDir ? _self.isDir : isDir // ignore: cast_nullable_to_non_nullable
as bool,size: freezed == size ? _self.size : size // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,hash: null == hash ? _self.hash : hash // ignore: cast_nullable_to_non_nullable
as String,purged: null == purged ? _self.purged : purged // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$WorkProgress {

 PlatformInt64 get done; PlatformInt64 get total; String get label;
/// Create a copy of WorkProgress
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$WorkProgressCopyWith<WorkProgress> get copyWith => _$WorkProgressCopyWithImpl<WorkProgress>(this as WorkProgress, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as WorkProgress;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is WorkProgress&&(identical(other.done, _this.done) || other.done == _this.done)&&(identical(other.total, _this.total) || other.total == _this.total)&&(identical(other.label, _this.label) || other.label == _this.label));
}


@override
int get hashCode {
  final _this = this as WorkProgress;
  return Object.hash(runtimeType,_this.done,_this.total,_this.label);
}

@override
String toString() {
  final _this = this as WorkProgress;
  return 'WorkProgress(done: ${_this.done}, total: ${_this.total}, label: ${_this.label})';
}


}

/// @nodoc
abstract mixin class $WorkProgressCopyWith<$Res>  {
  factory $WorkProgressCopyWith(WorkProgress value, $Res Function(WorkProgress) _then) = _$WorkProgressCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 done, PlatformInt64 total, String label
});




}
/// @nodoc
class _$WorkProgressCopyWithImpl<$Res>
    implements $WorkProgressCopyWith<$Res> {
  _$WorkProgressCopyWithImpl(this._self, this._then);

  final WorkProgress _self;
  final $Res Function(WorkProgress) _then;

/// Create a copy of WorkProgress
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? done = null,Object? total = null,Object? label = null,}) {
  return _then(WorkProgress(
done: null == done ? _self.done : done // ignore: cast_nullable_to_non_nullable
as PlatformInt64,total: null == total ? _self.total : total // ignore: cast_nullable_to_non_nullable
as PlatformInt64,label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,
  ));
}

}


/// Adds pattern-matching-related methods to [WorkProgress].
extension WorkProgressPatterns on WorkProgress {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _WorkProgress value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _WorkProgress() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _WorkProgress value)  $default,){
final _that = this;
switch (_that) {
case _WorkProgress():
return $default(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _WorkProgress value)?  $default,){
final _that = this;
switch (_that) {
case _WorkProgress() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( PlatformInt64 done,  PlatformInt64 total,  String label)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _WorkProgress() when $default != null:
return $default(_that.done,_that.total,_that.label);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( PlatformInt64 done,  PlatformInt64 total,  String label)  $default,) {final _that = this;
switch (_that) {
case _WorkProgress():
return $default(_that.done,_that.total,_that.label);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( PlatformInt64 done,  PlatformInt64 total,  String label)?  $default,) {final _that = this;
switch (_that) {
case _WorkProgress() when $default != null:
return $default(_that.done,_that.total,_that.label);case _:
  return null;

}
}

}

/// @nodoc


class _WorkProgress implements WorkProgress {
  const _WorkProgress({required this.done, required this.total, required this.label});
  

@override final  PlatformInt64 done;
@override final  PlatformInt64 total;
@override final  String label;

/// Create a copy of WorkProgress
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$WorkProgressCopyWith<_WorkProgress> get copyWith => __$WorkProgressCopyWithImpl<_WorkProgress>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _WorkProgress&&(identical(other.done, done) || other.done == done)&&(identical(other.total, total) || other.total == total)&&(identical(other.label, label) || other.label == label));
}


@override
int get hashCode {
    return Object.hash(runtimeType,done,total,label);
}

@override
String toString() {
    return 'WorkProgress(done: $done, total: $total, label: $label)';
}


}

/// @nodoc
abstract mixin class _$WorkProgressCopyWith<$Res> implements $WorkProgressCopyWith<$Res> {
  factory _$WorkProgressCopyWith(_WorkProgress value, $Res Function(_WorkProgress) _then) = __$WorkProgressCopyWithImpl;
@override @useResult
$Res call({
 PlatformInt64 done, PlatformInt64 total, String label
});




}
/// @nodoc
class __$WorkProgressCopyWithImpl<$Res>
    implements _$WorkProgressCopyWith<$Res> {
  __$WorkProgressCopyWithImpl(this._self, this._then);

  final _WorkProgress _self;
  final $Res Function(_WorkProgress) _then;

/// Create a copy of WorkProgress
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? done = null,Object? total = null,Object? label = null,}) {
  return _then(_WorkProgress(
done: null == done ? _self.done : done // ignore: cast_nullable_to_non_nullable
as PlatformInt64,total: null == total ? _self.total : total // ignore: cast_nullable_to_non_nullable
as PlatformInt64,label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

// dart format on
