<script setup lang="ts">
import { computed, useSlots } from 'vue'
import { useOptionalScreen } from '../../composables/useScreen'
import { conditionsHold } from '../../composables/useConditions'
import { __ } from '../../runtime/i18n'
import Tab from './Tab.vue'
import { objectArgs, type TabEntry } from './types'

/**
 * The tab bar of a layout (resolved by DetailPresenter::tabs())
 * or hand-written <Tab> children in the default slot; the `actions` slot sits
 * right-aligned inside the bordered row.
 */
const props = withDefaults(defineProps<{ tabs?: TabEntry[] | null; topPadding?: boolean | null }>(), { tabs: null, topPadding: null })

const slots = useSlots()
const screen = useOptionalScreen()
// A list host's body carries no chrome padding, so its tab bar supplies the
// gap under the page header itself — the list presenter decides
// (`list.tabsTopPadding`: not for a compact or minimal list). An explicit prop wins.
const padsTop = computed(() => props.topPadding ?? !!screen?.props.value.list?.tabsTopPadding)
const hasLayoutTabs = computed(() => (props.tabs?.length ?? 0) > 0)
const visible = (tab: TabEntry): boolean => conditionsHold(tab.show, screen?.state ?? {})
</script>

<template>
    <div v-if="hasLayoutTabs || slots.default" class="w-full shrink-0 pb-6" :class="{ 'pt-6': padsTop }">
        <div class="flex w-full border-b border-gray-300">
            <nav class="inline-block" :aria-label="__('Tabs')">
                <template v-if="hasLayoutTabs">
                    <template v-for="(tab, index) in tabs" :key="index">
                        <div v-if="tab.show" v-show="visible(tab)" class="inline-flex">
                            <Tab
                                :tab-number="tab.kind === 'panel' ? tab.number : null"
                                :href="tab.href ?? null"
                                :modal-route="tab.kind === 'modal' ? tab.modalRoute : null"
                                :component="tab.kind === 'modal' ? tab.modalComponent : null"
                                :arguments="objectArgs(tab.arguments)"
                                :active="!!tab.active"
                                >{{ tab.label }}</Tab
                            >
                        </div>
                        <Tab
                            v-else
                            :tab-number="tab.kind === 'panel' ? tab.number : null"
                            :href="tab.href ?? null"
                            :modal-route="tab.kind === 'modal' ? tab.modalRoute : null"
                            :component="tab.kind === 'modal' ? tab.modalComponent : null"
                            :arguments="objectArgs(tab.arguments)"
                            :active="!!tab.active"
                            >{{ tab.label }}</Tab
                        >
                    </template>
                </template>
                <slot v-else />
            </nav>

            <div v-if="slots.actions" class="ml-auto flex shrink-0 items-center gap-2 self-center pl-4"><slot name="actions" /></div>
        </div>
    </div>
</template>
