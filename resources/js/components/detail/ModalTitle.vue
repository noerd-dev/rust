<script setup lang="ts">
import { computed, useSlots } from 'vue'
import { useModalContext } from '@noerd/modal-vue'
import { usePageChrome } from '../../composables/usePageChrome'
import { useOptionalScreen } from '../../composables/useScreen'
import ListControls from '../table/ListControls.vue'
import Title from '../ui/Title.vue'

/**
 * The header row with the title and
 * the `actions` slot. Inside a modal the title names the dialog
 * (aria-labelledby of the panel) and the actions leave room for the panel
 * controls.
 *
 * On a list host with its OWN header slot (a list nested in tab panels) the
 * generic list controls are injected here, as the server presented them
 * (`list.header.hasControls`); `listControls: false` opts out and
 * `listControlsShow` gates their visibility (e.g. only on one tab).
 */
const props = withDefaults(defineProps<{ row?: boolean; listControls?: boolean; listControlsShow?: boolean }>(), {
    row: false,
    listControls: true,
    listControlsShow: true,
})

const slots = useSlots()
const modal = useModalContext()
const page = usePageChrome()
const screen = useOptionalScreen()

// Only the outermost page of a modal takes the modal chrome.
const isModal = !!modal?.isModal && !page?.isNestedPage

const injectsListControls = computed(() => props.listControls && !!screen?.props.value.list?.header?.hasControls)
</script>

<template>
    <div class="border-b border-gray-300 px-6 py-6" :class="{ 'lg:flex': !row }">
        <Title :row="row">
            <span class="contents" :id="isModal ? modal?.modalTitleId : undefined"><slot /></span>
            <div v-if="slots.actions || injectsListControls" class="ml-auto flex shrink-0 items-center gap-4" :class="isModal ? modal?.modalControlsClass : ''">
                <ListControls v-if="injectsListControls" v-show="listControlsShow" />
                <slot name="actions" />
            </div>
        </Title>
    </div>
</template>
