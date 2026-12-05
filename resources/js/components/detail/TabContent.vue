<script setup lang="ts">
import { computed, useSlots } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { conditionsHold } from '../../composables/useConditions'
import { provideDetailForm } from '../../composables/useDetailForm'
import DetailBlock from './DetailBlock.vue'
import TabPanel from './TabPanel.vue'
import TabPanels from './TabPanels.vue'
import Tabs from './Tabs.vue'
import type { FormData } from './types'

/**
 * The tab bar, one panel per numbered tab with the YAML
 * fields of that tab, and the slots `prependTab{n}` (above the fields),
 * `tab{n}` (below them), `blockActions` (head row of the tab-1 block) and the
 * default slot (tab 1). In quick-create mode only the mandatory fields render
 * as one column, without tabs and slots.
 */
const props = withDefaults(defineProps<{ form?: FormData | null; showBlock?: boolean }>(), { form: null, showBlock: true })

const screen = useScreen()
const slots = useSlots()
const data = computed<FormData | null>(() => props.form ?? (screen.props.value.form as FormData | null) ?? null)

provideDetailForm(
    computed(() => ({
        currency: data.value?.currency ?? { code: 'EUR', symbol: '€', decimal_separator: ',', thousands_separator: '.', symbol_position: 'after' },
        language: data.value?.language ?? null,
    })),
)

const panelVisible = (show: FormData['panels'][number]['show']): boolean => conditionsHold(show, screen.state)
</script>

<template>
    <!-- Quick create: the theme's grid padding is replaced by a fixed 8px top gap. -->
    <div v-if="data?.quickCreate && data.quickBlock" class="[&>div>div]:pt-2 [&>div>div]:pb-0">
        <DetailBlock :block="data.quickBlock" />
    </div>
    <template v-else-if="data">
        <Tabs :tabs="data.tabs" />

        <TabPanels>
            <TabPanel v-for="panel in data.panels" :key="panel.number" :number="panel.number" :show="panelVisible(panel.show)">
                <slot :name="`prependTab${panel.number}`" />

                <DetailBlock v-if="showBlock" :block="panel.block">
                    <template v-if="panel.number === 1 && slots.blockActions" #blockActions><slot name="blockActions" /></template>
                </DetailBlock>

                <slot :name="`tab${panel.number}`" />
                <slot v-if="panel.number === 1" />
            </TabPanel>
        </TabPanels>
    </template>
</template>
