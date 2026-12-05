<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useScreen } from '../../composables/useScreen'
import NoerdScreen from '../../components/NoerdScreen.vue'

/**
 * The quick menu: the tenant switcher in a
 * non-overflow row (its dropdown overlaps freely) and the YAML buttons —
 * nested screens — scrolling horizontally when they get too wide.
 */
const screen = useScreen()
const props = computed(() => screen.props.value)
const scroller = ref<HTMLElement | null>(null)
let observer: ResizeObserver | null = null

// noerdScrollShadow: hide the scrollbar thumb while nothing overflows.
function sync(): void {
    const element = scroller.value
    if (element) {
        element.classList.toggle('noerd-scrollbar-idle', element.scrollWidth <= element.clientWidth)
    }
}

onMounted(() => {
    sync()
    if (scroller.value && typeof ResizeObserver !== 'undefined') {
        observer = new ResizeObserver(sync)
        observer.observe(scroller.value)
        Array.from(scroller.value.children).forEach((child) => observer?.observe(child))
    }
})

onBeforeUnmount(() => observer?.disconnect())
</script>

<template>
    <div class="flex items-center gap-x-2 min-w-0 flex-1">
        <div v-if="props.tenantSwitcher" class="shrink-0">
            <NoerdScreen :payload="props.tenantSwitcher" />
        </div>

        <!-- overflow-x-scroll (not auto) keeps the 6px scrollbar track reserved and -mb-[6px]
             cancels it out of the layout, so the buttons stay vertically centered. -->
        <div ref="scroller" class="noerd-scrollbar noerd-scrollbar-idle flex items-center gap-x-2 overflow-x-scroll -mb-[6px] min-w-0 flex-1 p-1">
            <div v-for="button in props.buttons ?? []" :key="`quick-menu-${button.key}`" class="shrink-0">
                <NoerdScreen :payload="button.screen" />
            </div>
        </div>
    </div>
</template>
