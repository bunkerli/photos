import Foundation

private let monthsShort = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

/// "Sep 18, 2026 · 3:42 PM" from a wall clock (`formatTimestamp`, `photoTakenLabel`).
public func takenLabel(wallMs: Int64?) -> String {
    guard let wallMs else { return "Unknown date" }
    var utc = Calendar(identifier: .gregorian)
    utc.timeZone = TimeZone(identifier: "UTC")!
    let c = utc.dateComponents([.year, .month, .day, .hour, .minute], from: Date(timeIntervalSince1970: Double(wallMs) / 1000))
    let hour = c.hour ?? 0
    let hour12 = hour % 12 == 0 ? 12 : hour % 12
    return "\(monthsShort[(c.month ?? 1) - 1]) \(c.day ?? 1), \(c.year ?? 1970) · \(hour12):\(String(format: "%02d", c.minute ?? 0)) \(hour < 12 ? "AM" : "PM")"
}

/// "1.2 MB" (`formatBytes`).
public func formatBytes(_ bytes: Int64?) -> String {
    guard let bytes else { return "" }
    if bytes < 1024 { return "\(bytes) B" }
    let units = ["KB", "MB", "GB", "TB"]
    var value = Double(bytes)
    var unit = -1
    while value >= 1024 && unit < units.count - 1 {
        value /= 1024
        unit += 1
    }
    return String(format: value < 10 ? "%.1f" : "%.0f", value) + " " + units[unit]
}

public func coordinatesLabel(_ latitude: Double?, _ longitude: Double?) -> String? {
    guard let lat = latitude, let lon = longitude else { return nil }
    return String(format: "%.4f° %@, %.4f° %@", abs(lat), lat < 0 ? "S" : "N", abs(lon), lon < 0 ? "W" : "E")
}

private let isoFraction: ISO8601DateFormatter = {
    let f = ISO8601DateFormatter()
    f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    return f
}()
private let isoPlain = ISO8601DateFormatter()
private let monthsFull = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]

public func parseTimestamp(_ raw: String) -> Date? {
    let text = raw.replacingOccurrences(of: #"(\.\d{3})\d+"#, with: "$1", options: .regularExpression)
    return isoFraction.date(from: text) ?? isoPlain.date(from: text) ?? {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "yyyy-MM-dd'T'HH:mm:ss.SSSSSS"
        return f.date(from: text)
    }()
}

private func clock(_ c: DateComponents) -> String {
    let hour = c.hour ?? 0
    return "\(hour % 12 == 0 ? 12 : hour % 12):\(String(format: "%02d", c.minute ?? 0)) \(hour < 12 ? "AM" : "PM")"
}

private func local(_ date: Date) -> DateComponents {
    Calendar.current.dateComponents([.year, .month, .day, .hour, .minute], from: date)
}

/// "Sep 18, 2026 · 3:42 PM" in local time (`formatTimestamp`).
public func formatTimestamp(_ text: String) -> String {
    guard let date = parseTimestamp(text) else { return text }
    let c = local(date)
    return "\(monthsShort[(c.month ?? 1) - 1]) \(c.day ?? 1), \(c.year ?? 1970) · \(clock(c))"
}

/// "Sep 18, 3:42 PM", with the year when it is not this one (`formatShortDateTime`).
public func formatShortDateTime(_ text: String) -> String {
    guard let date = parseTimestamp(text) else { return text }
    let c = local(date)
    let day = "\(monthsShort[(c.month ?? 1) - 1]) \(c.day ?? 1)"
    return "\(c.year == Calendar.current.component(.year, from: Date()) ? day : "\(day), \(c.year ?? 1970)"), \(clock(c))"
}

/// "September 18, 2026 at 3:42 PM" (`formatFullTimestamp`).
public func formatFullTimestamp(_ text: String) -> String {
    guard let date = parseTimestamp(text) else { return text }
    let c = local(date)
    return "\(monthsFull[(c.month ?? 1) - 1]) \(c.day ?? 1), \(c.year ?? 1970) at \(clock(c))"
}
