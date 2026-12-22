package com.projectgraphite.slate

import com.projectgraphite.slate.link.ContainerUse
import com.projectgraphite.slate.link.Docker
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.usageText
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DockerTest {
    private fun read(text: String) = wire.decodeFromString(Docker.serializer(), text)

    @Test
    fun projectsAreCountedAndTroubleIsSeen() {
        val docker = read(
            """{"running":true,"installed":true,"projects":[{"name":"shop","containers":[
                {"id":"a","name":"shop-web-1","service":"web","image":"web","state":"running","status":"Up 3 hours (unhealthy)","health":"unhealthy",
                 "ports":[{"host":8080,"container":80,"kind":"tcp"},{"host":8080,"container":81,"kind":"tcp"},{"host":53,"container":53,"kind":"udp"}]},
                {"id":"b","name":"shop-db-1","service":null,"image":"db","state":"exited","status":"Exited (0)","health":null,"ports":[]}]},
                {"name":"","containers":[]}]}""",
        )
        assertEquals("1 of 2 running", docker.summary())
        assertEquals(listOf("shop", "Other containers"), docker.projects.map { it.title })
        assertTrue(docker.containers.first().troubled)
        assertEquals(listOf(8080), docker.containers.first().webPorts)
    }

    @Test
    fun aStoppedEngineSaysWhy() {
        val docker = read("""{"running":false,"installed":true,"why":"Docker Desktop is not running"}""")
        assertEquals("Docker Desktop is not running", docker.why)
        assertEquals("No containers", docker.summary())
    }

    @Test
    fun memoryAndProcessorReadShort() {
        assertEquals("12.5%, 240 MB", usageText(ContainerUse(12.5, 240)))
        assertEquals("1.5 GB", usageText(ContainerUse(null, 1_536)))
    }
}
