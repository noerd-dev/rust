<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../composables/useScreen'
import NoerdScreen from '../../components/NoerdScreen.vue'

/**
 * The dashboard widgets (app-configs/dashboard-widgets.yml). The server
 * presents each widget's size as its inline style (app-tile units: tile =
 * 9rem, gutter = 1.5rem), so a 2-wide widget aligns with two app tiles.
 */
const screen = useScreen()
const widgets = computed<Array<{ key: string; width: number; height: number; style: string; screen: any }>>(() => screen.props.value.widgets ?? [])
</script>

<template>
    <div>
        <div v-if="widgets.length" class="flex flex-wrap">
            <div
                v-for="widget in widgets"
                :key="`dashboard-widget-${widget.key}`"
                class="mr-6 mt-6"
                :style="widget.style"
            >
                <NoerdScreen :payload="widget.screen" />
            </div>
        </div>
    </div>
</template>
