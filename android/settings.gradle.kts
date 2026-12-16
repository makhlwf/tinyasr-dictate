// Google's mirror of Maven Central comes first. A build here once failed with "Received status
// code 429 from server: Too Many Requests" from repo.maven.apache.org while resolving junit, which
// is an infrastructure error on Maven Central's side, not a fault in this project. The mirror
// serves the same coordinates from a different host, so asking it first keeps that rate limit out
// of the build path; mavenCentral() stays as the fallback.
pluginManagement {
    repositories {
        maven("https://maven-central.storage-download.googleapis.com/maven2/")
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositories {
        maven("https://maven-central.storage-download.googleapis.com/maven2/")
        google()
        mavenCentral()
    }
}

rootProject.name = "tinyasr-dictate"
include(":app")
